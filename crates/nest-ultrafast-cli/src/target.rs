//! `build --target <platform>`: the platforms nest-ultrafast ships engines for, the one
//! this CLI was built for, and what platform an engine binary is.
//!
//! The table is the one the npm launcher and `scripts/npm/pack.mjs` read,
//! `npm/nest-ultrafast/lib/platforms.json`, compiled in. A cross build only attaches the
//! program to another platform's prebuilt engine, so it needs that engine and nothing
//! else: no cross compiler, no cargo (docs/architecture.md, Distribution).

use std::{fmt, sync::OnceLock};

use serde::Deserialize;

const TABLE: &str = include_str!("../../../npm/nest-ultrafast/lib/platforms.json");

/// One entry of `platforms.json`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Platform {
    #[serde(skip)]
    pub name: String,
    /// npm's `os`: `darwin` or `linux`.
    pub os: String,
    /// npm's `cpu`: `arm64` or `x64`.
    pub cpu: String,
    /// npm's `libc` on Linux: `glibc` or `musl`.
    #[serde(default)]
    pub libc: Option<String>,
    /// The Rust target triple the binaries are built for.
    pub rust: String,
}

/// Every platform, sorted by name.
pub fn all() -> &'static [Platform] {
    static PLATFORMS: OnceLock<Vec<Platform>> = OnceLock::new();
    PLATFORMS.get_or_init(|| {
        let table: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(TABLE).expect("platforms.json is a JSON object");
        let mut platforms: Vec<Platform> = table
            .into_iter()
            .map(|(name, entry)| Platform {
                name,
                ..serde_json::from_value(entry).expect("a platforms.json entry")
            })
            .collect();
        // serde_json's `preserve_order` (enabled for the workspace by Prisma's query
        // compiler) keeps the file's order: sort here rather than rely on the map.
        platforms.sort_by(|a, b| a.name.cmp(&b.name));
        platforms
    })
}

pub fn names() -> Vec<&'static str> {
    all()
        .iter()
        .map(|platform| platform.name.as_str())
        .collect()
}

pub fn find(name: &str) -> Option<&'static Platform> {
    all().iter().find(|platform| platform.name == name)
}

/// The platform this CLI was compiled for, if it is one of the table's.
pub fn host() -> Option<&'static Platform> {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    let cpu = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => other,
    };
    let libc = if os != "linux" {
        None
    } else if cfg!(target_env = "musl") {
        Some("musl")
    } else {
        Some("glibc")
    };
    all().iter().find(|platform| {
        platform.os == os && platform.cpu == cpu && platform.libc.as_deref() == libc
    })
}

/// What an executable is built for, as far as choosing a platform goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Executable {
        os: &'static str,
        cpu: &'static str,
        libc: Option<&'static str>,
    },
    /// Anything else, said in words.
    Other(String),
}

impl Kind {
    /// Whether this is an executable of `platform`.
    pub fn is(&self, platform: &Platform) -> bool {
        match self {
            Kind::Executable { os, cpu, libc } => {
                *os == platform.os && *cpu == platform.cpu && *libc == platform.libc.as_deref()
            }
            Kind::Other(_) => false,
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Kind::Executable { os, cpu, libc } => {
                write!(f, "a {os} {cpu}")?;
                if let Some(libc) = libc {
                    write!(f, " {libc}")?;
                }
                f.write_str(" executable")
            }
            Kind::Other(what) => f.write_str(what),
        }
    }
}

/// The platform of an executable, read from its header the way `scripts/npm/pack.mjs`
/// checks the binaries it packs: a thin 64-bit Mach-O and its cpu, or a 64-bit ELF, its
/// machine and its loader (`PT_INTERP`): glibc's `ld-linux`, or none or `ld-musl` for musl.
pub fn kind(bytes: &[u8]) -> Kind {
    if bytes.len() < 64 {
        return Kind::Other("too short to be an executable".into());
    }
    if bytes.starts_with(&[0xca, 0xfe, 0xba, 0xbe]) {
        return Kind::Other("a universal (fat) Mach-O".into());
    }
    if u32_at(bytes, 0) == Some(0xfeed_facf) {
        let cpu = match u32_at(bytes, 4) {
            Some(0x0100_000c) => "arm64",
            Some(0x0100_0007) => "x64",
            other => {
                return Kind::Other(format!(
                    "a Mach-O for cpu type {:#x}",
                    other.unwrap_or_default()
                ));
            }
        };
        return Kind::Executable {
            os: "darwin",
            cpu,
            libc: None,
        };
    }
    if bytes.starts_with(b"\x7fELF") {
        if bytes[4] != 2 || bytes[5] != 1 {
            return Kind::Other("an ELF that is not 64-bit little-endian".into());
        }
        let cpu = match u16_at(bytes, 18) {
            Some(62) => "x64",
            Some(183) => "arm64",
            other => return Kind::Other(format!("an ELF for machine {}", other.unwrap_or(0))),
        };
        let libc = match elf_interpreter(bytes) {
            None => return Kind::Other("an ELF whose program headers cannot be read".into()),
            Some(None) => "musl",
            Some(Some(loader)) if loader.contains("ld-musl") => "musl",
            Some(Some(loader)) if loader.contains("ld-linux") => "glibc",
            Some(Some(loader)) => return Kind::Other(format!("an ELF with the loader {loader}")),
        };
        return Kind::Executable {
            os: "linux",
            cpu,
            libc: Some(libc),
        };
    }
    if bytes.starts_with(b"MZ") {
        return Kind::Other("a Windows executable".into());
    }
    Kind::Other("not an executable".into())
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn usize_at(bytes: &[u8], at: usize) -> Option<usize> {
    let value = u64::from_le_bytes(bytes.get(at..at.checked_add(8)?)?.try_into().ok()?);
    usize::try_from(value).ok()
}

/// The `PT_INTERP` path of a 64-bit little-endian ELF: `Some(None)` for none, `None` if
/// the program headers are cut off.
fn elf_interpreter(bytes: &[u8]) -> Option<Option<String>> {
    const PT_INTERP: u32 = 3;
    let (offset, size, count) = (
        usize_at(bytes, 32)?,
        usize::from(u16_at(bytes, 54)?),
        u16_at(bytes, 56)?,
    );
    for index in 0..usize::from(count) {
        let header = offset.checked_add(index.checked_mul(size)?)?;
        if u32_at(bytes, header)? == PT_INTERP {
            let start = usize_at(bytes, header.checked_add(8)?)?;
            let length = usize_at(bytes, header.checked_add(32)?)?;
            let path = bytes.get(start..start.checked_add(length)?)?;
            let path = String::from_utf8_lossy(path);
            return Some(Some(path.trim_end_matches('\0').to_owned()));
        }
    }
    Some(None)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A 64-bit ELF header for `machine`, with a `PT_INTERP` naming `loader` if given.
    pub(crate) fn elf(machine: u16, loader: Option<&str>) -> Vec<u8> {
        let mut bytes = vec![0u8; 64];
        bytes[..4].copy_from_slice(b"\x7fELF");
        bytes[4] = 2; // 64-bit
        bytes[5] = 1; // little-endian
        bytes[18..20].copy_from_slice(&machine.to_le_bytes());
        bytes[32..40].copy_from_slice(&64u64.to_le_bytes()); // e_phoff
        bytes[54..56].copy_from_slice(&56u16.to_le_bytes()); // e_phentsize
        if let Some(loader) = loader {
            bytes[56..58].copy_from_slice(&1u16.to_le_bytes()); // e_phnum
            let mut header = vec![0u8; 56];
            header[..4].copy_from_slice(&3u32.to_le_bytes()); // PT_INTERP
            header[8..16].copy_from_slice(&120u64.to_le_bytes()); // p_offset
            let path = format!("{loader}\0");
            header[32..40].copy_from_slice(&(path.len() as u64).to_le_bytes()); // p_filesz
            bytes.extend(header);
            bytes.extend(path.as_bytes());
        }
        bytes
    }

    /// A thin 64-bit Mach-O header for `cpu_type`.
    pub(crate) fn macho(cpu_type: u32) -> Vec<u8> {
        let mut bytes = vec![0u8; 64];
        bytes[..4].copy_from_slice(&0xfeed_facfu32.to_le_bytes());
        bytes[4..8].copy_from_slice(&cpu_type.to_le_bytes());
        bytes
    }

    fn platform(name: &str) -> &'static Platform {
        find(name).unwrap()
    }

    #[test]
    fn the_table_is_the_six_platforms_of_the_npm_packages() {
        assert_eq!(
            names(),
            [
                "darwin-arm64",
                "darwin-x64",
                "linux-arm64-gnu",
                "linux-arm64-musl",
                "linux-x64-gnu",
                "linux-x64-musl"
            ]
        );
        assert_eq!(platform("linux-x64-musl").rust, "x86_64-unknown-linux-musl");
        assert_eq!(platform("darwin-arm64").libc, None);
        assert!(find("win32-x64").is_none());
    }

    #[test]
    fn the_host_is_a_platform_of_the_table() {
        // Every machine the tests run on (macOS arm64, Linux CI) has a package.
        let host = host().expect("this machine is one of the platforms");
        assert!(kind(&std::fs::read(std::env::current_exe().unwrap()).unwrap()).is(host));
    }

    #[test]
    fn reads_the_platform_of_an_executable() {
        let cases: [(Vec<u8>, &str); 6] = [
            (macho(0x0100_000c), "darwin-arm64"),
            (macho(0x0100_0007), "darwin-x64"),
            (
                elf(62, Some("/lib64/ld-linux-x86-64.so.2")),
                "linux-x64-gnu",
            ),
            (
                elf(183, Some("/lib/ld-linux-aarch64.so.1")),
                "linux-arm64-gnu",
            ),
            (elf(62, None), "linux-x64-musl"),
            (
                elf(183, Some("/lib/ld-musl-aarch64.so.1")),
                "linux-arm64-musl",
            ),
        ];
        for (bytes, name) in &cases {
            for other in all() {
                assert_eq!(
                    kind(bytes).is(other),
                    other.name == *name,
                    "{name} as {}",
                    other.name
                );
            }
        }
        assert_eq!(
            kind(&elf(62, None)).to_string(),
            "a linux x64 musl executable"
        );
        assert_eq!(
            kind(&macho(0x0100_000c)).to_string(),
            "a darwin arm64 executable"
        );
    }

    #[test]
    fn anything_else_is_said_in_words() {
        let mut fat = macho(0);
        fat[..4].copy_from_slice(&[0xca, 0xfe, 0xba, 0xbe]);
        let mut windows = vec![0u8; 64];
        windows[..2].copy_from_slice(b"MZ");
        let cases = [
            (b"short".to_vec(), "too short to be an executable"),
            (fat, "a universal (fat) Mach-O"),
            (macho(18), "a Mach-O for cpu type 0x12"),
            (elf(3, None), "an ELF for machine 3"),
            (
                elf(62, Some("/lib/ld-other.so")),
                "an ELF with the loader /lib/ld-other.so",
            ),
            (windows, "a Windows executable"),
            (vec![b'x'; 64], "not an executable"),
        ];
        for (bytes, expected) in cases {
            let kind = kind(&bytes);
            assert_eq!(kind.to_string(), expected);
            assert!(all().iter().all(|platform| !kind.is(platform)));
        }
    }
}
