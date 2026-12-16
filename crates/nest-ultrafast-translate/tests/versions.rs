//! The version policy's spec syntax, read the same way by the translator
//! (`packages::version_matches`) and the frontend (`frontend/lib/versions.mjs`): every
//! case below is asserted on both, the frontend's through Node.

use std::{path::Path, process::Command};

use nest_ultrafast_translate::packages::{is_tested_range, version_matches};

/// `(spec, version, matches)`
const CASES: &[(&str, &str, bool)] = &[
    // An exact spec.
    ("1.54.0", "1.54.0", true),
    ("1.54.0", "1.54.1", false),
    ("1.54.0", "1.54.0+build.5", true),
    ("1.54.0", "1.54.0-rc.1", false),
    ("1.0.0-rc.1", "1.0.0-rc.1", true),
    ("1.0.0-rc.1", "1.0.0", false),
    // A range: the floor exactly, inside, the ceiling exactly, around both.
    (">=12.1.1 <13.0.0", "12.1.1", true),
    (">=12.1.1 <13.0.0", "12.1.0", false),
    (">=12.1.1 <13.0.0", "11.99.99", false),
    (">=12.1.1 <13.0.0", "12.9.9", true),
    (">=12.1.1 <13.0.0", "12.999.999", true),
    (">=12.1.1 <13.0.0", "13.0.0", false),
    (">=12.1.1 <13.0.0", "13.0.1", false),
    // Prereleases are outside, below and at the ceiling and in between.
    (">=12.1.1 <13.0.0", "13.0.0-beta.1", false),
    (">=12.6.2 <13.0.0", "12.7.0-rc.1", false),
    (">=12.6.2 <13.0.0", "12.6.2-alpha", false),
    // Build metadata is ignored.
    (">=12.6.2 <13.0.0", "12.6.2+sha.abc", true),
    (">=12.6.2 <13.0.0", "13.0.0+sha.abc", false),
    // 0.x: up to the next minor.
    (">=0.3.30 <0.4.0", "0.3.30", true),
    (">=0.3.30 <0.4.0", "0.3.131", true),
    (">=0.3.30 <0.4.0", "0.3.29", false),
    (">=0.3.30 <0.4.0", "0.4.0", false),
    (">=0.3.30 <0.4.0", "0.3.31-beta.1", false),
    // Not versions, and not specs.
    (">=0.3.30 <0.4.0", "0.3", false),
    (">=0.3.30 <0.4.0", "0.3.030", false),
    (">=0.3.30 <0.4.0", "", false),
    (">=12.1.1 <13.0.0", "v12.1.1", false),
    (">=12.1.1 <13.0.0", "12.1.1 ", false),
    (">=13.0.0 <12.1.1", "12.5.0", false),
    (">=12.1.1 <13.0.0-rc.1", "12.5.0", false),
    (">=12.1.1", "12.5.0", false),
    (">=12.1.1  <13.0.0", "12.5.0", false),
    ("^12.1.1", "12.5.0", false),
    ("12.x", "12.5.0", false),
];

/// `(spec, is the policy's range)`
const TESTED_RANGES: &[(&str, bool)] = &[
    (">=12.1.1 <13.0.0", true),
    (">=0.3.30 <0.4.0", true),
    (">=0.15.1 <0.16.0", true),
    (">=12.1.1 <14.0.0", false),
    (">=12.1.1 <12.2.0", false),
    (">=0.3.30 <1.0.0", false),
    ("12.1.1", false),
];

fn frontend(script: &str) -> serde_json::Value {
    let module = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../frontend/lib/versions.mjs");
    let module = module.canonicalize().expect("frontend/lib/versions.mjs");
    let source = format!(
        "import * as versions from {:?}; process.stdout.write(JSON.stringify(await ({script})(versions)));",
        format!("file://{}", module.display())
    );
    let output = Command::new("node")
        .args(["--input-type=module", "-e", &source])
        .output()
        .expect("node runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("JSON")
}

#[test]
fn specs_match_versions_alike_in_the_translator_and_the_frontend() {
    let cases = serde_json::to_string(CASES).unwrap();
    let frontend = frontend(&format!(
        "(v) => {cases}.map(([spec, version]) => v.versionMatches(spec, version))"
    ));
    for (index, (spec, version, expected)) in CASES.iter().enumerate() {
        assert_eq!(
            version_matches(spec, version),
            *expected,
            "translator: {spec:?} {version:?}"
        );
        assert_eq!(frontend[index], *expected, "frontend: {spec:?} {version:?}");
    }
}

#[test]
fn tested_ranges_run_to_the_next_major_in_the_translator_and_the_frontend() {
    let cases = serde_json::to_string(TESTED_RANGES).unwrap();
    let frontend = frontend(&format!(
        "(v) => {cases}.map(([spec]) => v.isTestedRange(spec))"
    ));
    for (index, (spec, expected)) in TESTED_RANGES.iter().enumerate() {
        assert_eq!(is_tested_range(spec), *expected, "translator: {spec:?}");
        assert_eq!(frontend[index], *expected, "frontend: {spec:?}");
    }
}

/// The documented exact pins (docs/architecture.md#version-policy): a dependency whose
/// newer version would answer differently where the difftest does not look.
const EXACT_PINS: &[&str] = &["mime-types", "mime-db"];

/// Supported packages pinned to one exact version (docs/architecture.md#version-policy):
/// Prisma's query compiler and plan format change with every release, so its client is
/// supported at exactly the version whose engine nest-ultrafast links.
const EXACT_PACKAGES: &[&str] = &["@prisma/client"];

/// Every supported package and Nest core take their tested version up to the next
/// major; what they run is such a range too, or one of the documented exact pins.
#[test]
fn the_frontend_registries_follow_the_policy() {
    let packages =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../frontend/lib/packages/index.mjs");
    let packages = packages
        .canonicalize()
        .expect("frontend/lib/packages/index.mjs");
    let specs = frontend(&format!(
        "async (v) => {{ const {{ PACKAGES }} = await import({:?}); return [...PACKAGES, ...PACKAGES.flatMap((p) => Object.values(p.strategies ?? {{}})), v.NEST_CORE, v.VALIDATION_PIPE, v.CLASS_SERIALIZER].map((p) => [p.specifier, p.versions ?? null, (p.runtime ?? []).map(([name, spec]) => [name, spec])]) }}",
        format!("file://{}", packages.display())
    ));
    let specs = specs.as_array().unwrap();
    assert_eq!(
        specs.len(),
        16,
        "nine packages, typeorm (whose `DataSource` @nestjs/typeorm provides), @prisma/client, two passport strategies, Nest core and two Nest classes"
    );
    let mut pinned = Vec::new();
    for entry in specs {
        let specifier = entry[0].as_str().unwrap();
        for spec in entry[1].as_array().into_iter().flatten() {
            let spec = spec.as_str().unwrap();
            if EXACT_PACKAGES.contains(&specifier) {
                assert!(
                    !spec.starts_with(">=") && version_matches(spec, spec),
                    "{specifier}: {spec} is a documented exact pin"
                );
                continue;
            }
            assert!(is_tested_range(spec), "{specifier}: {spec}");
        }
        for dep in entry[2].as_array().unwrap() {
            let name = dep[0].as_str().unwrap();
            // A list of ranges: any of them (typeorm's two majors).
            if let Some(specs) = dep[1].as_array() {
                for spec in specs {
                    let spec = spec.as_str().unwrap();
                    assert!(is_tested_range(spec), "{specifier} runs {name} {spec}");
                }
                continue;
            }
            let spec = dep[1].as_str().unwrap();
            if is_tested_range(spec) {
                continue;
            }
            assert!(
                EXACT_PINS.contains(&name)
                    && !spec.starts_with(">=")
                    && version_matches(spec, spec),
                "{specifier} runs {name} {spec}: a tested range, or a documented exact pin"
            );
            pinned.push(name);
        }
    }
    assert_eq!(pinned, EXACT_PINS);
}
