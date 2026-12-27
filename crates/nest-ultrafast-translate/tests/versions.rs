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
    // The floors: Nest core 12.0.0 (M18; its first 12.x release), @nestjs/swagger 12.1.2.
    (">=12.0.0 <13.0.0", "12.0.0", true),
    (">=12.0.0 <13.0.0", "12.4.2", true),
    (">=12.0.0 <13.0.0", "11.2.14", false),
    (">=12.0.0 <13.0.0", "12.0.0-alpha.7", false),
    (">=12.1.2 <13.0.0", "12.1.2", true),
    (">=12.1.2 <13.0.0", "12.1.1", false),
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

/// `(installed, fixing release, installed before it)`: frontend/lib/versions.mjs
/// `installedBefore`, which only the frontend reads (`FIXED_IN`).
const BEFORE: &[(&str, &str, bool)] = &[
    ("12.5.0", "12.6.1", true),
    ("12.6.0", "12.6.1", true),
    ("12.6.1", "12.6.1", false),
    ("12.6.3", "12.6.1", false),
    ("13.0.0", "12.6.1", false),
    // A prerelease of the fixing release comes before it.
    ("12.6.1-rc.1", "12.6.1", true),
    ("12.6.1+build.5", "12.6.1", false),
    ("12.1.2", "12.1.3", true),
    // Nothing readable installed: the version policy reports that itself.
    ("", "12.6.1", false),
    ("12.6", "12.6.1", false),
];

#[test]
fn installed_before_a_fixing_release_in_the_frontend() {
    let cases = serde_json::to_string(BEFORE).unwrap();
    // `installedBefore` reads the version from a directory: write each one into a scratch
    // package next to the others.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("installed-before");
    let _ = std::fs::remove_dir_all(&root);
    for (index, (version, ..)) in BEFORE.iter().enumerate() {
        let dir = root.join(index.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("package.json"),
            format!(r#"{{ "name": "x", "version": "{version}" }}"#),
        )
        .unwrap();
    }
    let installed = frontend(&format!(
        "(v) => {cases}.map(([, fixed], i) => v.installedBefore({:?} + '/' + i, fixed))",
        root.display().to_string()
    ));
    for (index, (version, fixed, expected)) in BEFORE.iter().enumerate() {
        let got = &installed[index];
        if *expected {
            assert_eq!(got, version, "{version} before {fixed}");
        } else {
            assert!(got.is_null(), "{version} before {fixed}: {got}");
        }
    }
    // No directory at all (the package is not installed where Node looks).
    assert!(frontend("(v) => v.installedBefore(null, '12.6.1')").is_null());
    // Every fixing release lies inside its package's range, above the floor: below the
    // floor the range refuses the release anyway, above the ceiling it is not supported.
    let packages =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../frontend/lib/packages/index.mjs");
    let packages = packages
        .canonicalize()
        .expect("frontend/lib/packages/index.mjs");
    // Nest's own packages take Nest core's range (`@nestjs/platform-express` is also the
    // specifier of its multer module, whose own floor stays 12.5.0).
    let fixes = frontend(&format!(
        "async (v) => {{ const {{ PACKAGES, PENDING_PACKAGES }} = await import({:?}); const specs = [v.NEST_CORE, ...PACKAGES, ...PENDING_PACKAGES]; const nest = ['@nestjs/core', '@nestjs/common', '@nestjs/platform-express', '@nestjs/platform-fastify']; return Object.values(v.FIXED_IN).map((f) => [f.specifier, f.version, nest.includes(f.specifier) ? v.NEST_CORE.versions : specs.find((p) => p.specifier === f.specifier)?.versions ?? null]) }}",
        format!("file://{}", packages.display())
    ));
    let fixes = fixes.as_array().unwrap();
    // Nest core (1, M18's 3 refusals below 12.5.0, and ParseUUIDPipe's versions and the
    // Logger instances), swagger, M17's schedule (3) and throttler (4), M23's three packages
    // of an application on Fastify, and M24's gateways.
    assert_eq!(fixes.len(), 18, "{fixes:?}");
    for fix in fixes {
        let (specifier, version) = (fix[0].as_str().unwrap(), fix[1].as_str().unwrap());
        let ranges = fix[2].as_array().expect(specifier);
        assert!(
            ranges.iter().any(|range| {
                let range = range.as_str().unwrap();
                version_matches(range, version) && !range.starts_with(&format!(">={version} "))
            }),
            "{specifier} {version} is not above the floor of {ranges:?}"
        );
    }
}

/// The `releases` record (M18, `MODELLED_IN`, `releasesOf`): every switch names a fixing
/// release inside its package's range above the floor (express: the range Nest core runs
/// it in), and is `false` exactly while a package it names is installed before it, each
/// package resolved as Nest loads it from `@nestjs/core`.
#[test]
fn release_switches_follow_the_installed_packages() {
    let switches = frontend(
        "(v) => v.RELEASES.map((name) => { const m = v.MODELLED_IN[name]; const range = (s) => ({ express: v.NEST_CORE.runtime.find(([n]) => n === 'express')[1], hbs: '>=4.1.1 <5.0.0', handlebars: '>=4.7.6 <5.0.0' })[s] ?? v.NEST_CORE.versions[0]; return [name, [m.specifier, ...(m.also ?? [])], m.version, [m.specifier, ...(m.also ?? [])].map(range)] })",
    );
    let switches = switches.as_array().unwrap();
    assert_eq!(switches.len(), 24, "{switches:?}");
    for switch in switches {
        let version = switch[2].as_str().unwrap();
        for range in switch[3].as_array().unwrap() {
            let range = range.as_str().unwrap();
            assert!(
                version_matches(range, version) && !range.starts_with(&format!(">={version} ")),
                "{switch:?}: {version} is not above the floor of {range}"
            );
        }
    }
    // An install laid out as npm nests it: @nestjs/common and @nestjs/platform-express in
    // @nestjs/core's own node_modules, express in @nestjs/platform-express's.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("releases-of");
    let install = |name: &str, core: &str, common: &str, platform: &str, express: &str| {
        let core_dir = root.join(name).join("node_modules/@nestjs/core");
        let platform_dir = core_dir.join("node_modules/@nestjs/platform-express");
        for (dir, package, version) in [
            (core_dir.clone(), "@nestjs/core", core),
            (
                core_dir.join("node_modules/@nestjs/common"),
                "@nestjs/common",
                common,
            ),
            (platform_dir.clone(), "@nestjs/platform-express", platform),
            (
                platform_dir.join("node_modules/express"),
                "express",
                express,
            ),
        ] {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("package.json"),
                format!(r#"{{ "name": "{package}", "version": "{version}" }}"#),
            )
            .unwrap();
        }
        core_dir
    };
    let _ = std::fs::remove_dir_all(&root);
    let cases: &[(&str, [&str; 4], &[&str])] = &[
        (
            "floor",
            ["12.0.1", "12.0.0", "12.0.1", "5.2.1"],
            &[
                "prefixNotFound",
                "excludedNotFound",
                "builtinErrorCode",
                "uuidV3Variant",
                "uuidAll",
                "consoleLogger1211",
                "loggerArgs",
                "stripFalsyConstructor",
                "express53",
                "propertyHierarchy",
                "flushOnInitFailure",
                "listenFlush",
                "filterErrorCode",
                "jsonContentType",
                "objectBodyWarning",
                "sseMessageCopy",
                "sseErrorEvent",
                "schemaPathKeys",
                "schemaMessagesCut",
                "schemaItemsInTurn",
                "renderCopies",
                "closesOnShutdown",
            ],
        ),
        // Each boundary: the release before it, then the fixing release.
        (
            "12.0.2",
            ["12.0.2", "12.0.2", "12.0.2", "5.2.1"],
            &[
                "excludedNotFound",
                "uuidAll",
                "consoleLogger1211",
                "loggerArgs",
                "stripFalsyConstructor",
                "express53",
                "propertyHierarchy",
                "flushOnInitFailure",
                "listenFlush",
                "jsonContentType",
                "objectBodyWarning",
                "sseMessageCopy",
                "sseErrorEvent",
                "schemaPathKeys",
                "schemaMessagesCut",
                "schemaItemsInTurn",
                "renderCopies",
                "closesOnShutdown",
            ],
        ),
        (
            "12.1.1",
            ["12.1.1", "12.1.1", "12.1.1", "5.2.1"],
            &[
                "excludedNotFound",
                "loggerArgs",
                "stripFalsyConstructor",
                "express53",
                "propertyHierarchy",
                "flushOnInitFailure",
                "jsonContentType",
                "objectBodyWarning",
                "sseMessageCopy",
                "sseErrorEvent",
                "schemaMessagesCut",
                "schemaItemsInTurn",
                "renderCopies",
                "closesOnShutdown",
            ],
        ),
        // pe 12.1.2: `isJsonContentType`, not yet the object-body warning.
        (
            "12.1.2",
            ["12.1.2", "12.1.2", "12.1.2", "5.2.1"],
            &[
                "excludedNotFound",
                "loggerArgs",
                "stripFalsyConstructor",
                "express53",
                "propertyHierarchy",
                "flushOnInitFailure",
                "objectBodyWarning",
                "sseMessageCopy",
                "sseErrorEvent",
                "schemaMessagesCut",
                "schemaItemsInTurn",
                "renderCopies",
                "closesOnShutdown",
            ],
        ),
        (
            "12.1.3",
            ["12.1.3", "12.1.3", "12.1.3", "5.2.1"],
            &[
                "loggerArgs",
                "stripFalsyConstructor",
                "express53",
                "propertyHierarchy",
                "objectBodyWarning",
                "sseErrorEvent",
                "schemaMessagesCut",
                "schemaItemsInTurn",
                "renderCopies",
                "closesOnShutdown",
            ],
        ),
        (
            "12.2.0",
            ["12.2.0", "12.2.0", "12.2.0", "5.3.0"],
            &[
                "propertyHierarchy",
                "schemaMessagesCut",
                "schemaItemsInTurn",
                "renderCopies",
                "closesOnShutdown",
            ],
        ),
        (
            "12.4.0",
            ["12.4.0", "12.4.0", "12.4.0", "5.3.0"],
            &[
                "propertyHierarchy",
                "schemaMessagesCut",
                "schemaItemsInTurn",
                "renderCopies",
                "closesOnShutdown",
            ],
        ),
        (
            "12.4.1",
            ["12.4.1", "12.4.1", "12.4.1", "5.3.0"],
            &[
                "schemaMessagesCut",
                "schemaItemsInTurn",
                "renderCopies",
                "closesOnShutdown",
            ],
        ),
        // core 12.0.1 under the newest common/pe: only core's switches, filterErrorCode
        // (core) apart from builtinErrorCode (common).
        (
            "core-12.0.1",
            ["12.0.1", "12.6.3", "12.6.3", "5.3.0"],
            &[
                "excludedNotFound",
                "propertyHierarchy",
                "flushOnInitFailure",
                "listenFlush",
                "filterErrorCode",
                "sseMessageCopy",
                "sseErrorEvent",
                "schemaItemsInTurn",
                "closesOnShutdown",
            ],
        ),
        // A mixed install: excludedNotFound needs both core and platform-express.
        (
            "mixed",
            ["12.1.3", "12.5.0", "12.1.2", "5.3.0"],
            &[
                "excludedNotFound",
                "propertyHierarchy",
                "objectBodyWarning",
                "sseErrorEvent",
                "schemaItemsInTurn",
                "renderCopies",
                "closesOnShutdown",
            ],
        ),
        (
            "prerelease",
            ["12.1.3-rc.1", "12.6.3", "12.6.3", "5.3.0"],
            &[
                "excludedNotFound",
                "propertyHierarchy",
                "flushOnInitFailure",
                "sseMessageCopy",
                "sseErrorEvent",
                "schemaItemsInTurn",
                "closesOnShutdown",
            ],
        ),
        // The newest boundary, platform-express apart from core.
        ("12.7.0", ["12.7.0", "12.7.0", "12.7.0", "5.3.0"], &[]),
        (
            "platform-12.7.0",
            ["12.6.3", "12.7.0", "12.7.0", "5.3.0"],
            &[],
        ),
    ];
    let dirs: Vec<String> = cases
        .iter()
        .map(|(name, [core, common, platform, express], _)| {
            install(name, core, common, platform, express)
                .display()
                .to_string()
        })
        .collect();
    let got = frontend(&format!(
        "(v) => {}.map((dir) => v.releasesOf(dir))",
        serde_json::to_string(&dirs).unwrap()
    ));
    for (index, (name, _, off)) in cases.iter().enumerate() {
        let record = got[index].as_object().unwrap();
        assert_eq!(record.len(), 24, "{name}: {record:?}");
        for (switch, fixed) in record {
            assert_eq!(
                fixed.as_bool().unwrap(),
                !off.contains(&switch.as_str()),
                "{name}: {switch}"
            );
        }
    }
    // hbs from express and handlebars from hbs, each switch its own package's.
    let views: [(&str, &str, &[&str]); 4] = [
        ("4.1.1", "4.7.6", &["toHtmlChecked", "viewSettingsChecked"]),
        ("4.3.1", "4.7.10", &["viewSettingsChecked"]),
        ("4.4.0", "4.7.9", &["toHtmlChecked"]),
        ("4.4.0", "4.7.10", &[]),
    ];
    for (hbs, handlebars, off) in views {
        let core = install("views", "12.7.0", "12.7.0", "12.7.0", "5.3.0");
        let hbs_dir = core
            .join("node_modules/@nestjs/platform-express/node_modules/express/node_modules/hbs");
        let handlebars_dir = hbs_dir.join("node_modules/handlebars");
        std::fs::create_dir_all(&handlebars_dir).unwrap();
        for (dir, name, version) in [
            (&hbs_dir, "hbs", hbs),
            (&handlebars_dir, "handlebars", handlebars),
        ] {
            std::fs::write(
                dir.join("package.json"),
                format!(r#"{{ "name": "{name}", "version": "{version}" }}"#),
            )
            .unwrap();
        }
        let got = frontend(&format!("(v) => v.releasesOf({core:?})"));
        let mut old: Vec<&str> = got
            .as_object()
            .unwrap()
            .iter()
            .filter(|(_, fixed)| fixed.as_bool() == Some(false))
            .map(|(name, _)| name.as_str())
            .collect();
        old.sort_unstable();
        assert_eq!(old, off, "hbs {hbs}, handlebars {handlebars}");
    }
    // Nothing readable installed: every switch `true` (the version policy reports it).
    let none = frontend("(v) => v.releasesOf(null)");
    assert!(
        none.as_object()
            .unwrap()
            .values()
            .all(|v| v.as_bool() == Some(true)),
        "{none}"
    );
}

/// The documented exact pins (docs/architecture.md#version-policy): a dependency whose
/// newer version would answer differently where the difftest does not look (file-type:
/// every supported @nestjs/common pins it exactly, and each minor detects more; cron:
/// every @nestjs/schedule 12.x pins it exactly, and 4.4.2 rewrote the next-date search).
const EXACT_PINS: &[&str] = &["cron", "file-type", "mime-db", "mime-types"];

/// Supported packages pinned to one exact version (docs/architecture.md#version-policy):
/// Prisma's query compiler and plan format change with every release, so its client is
/// supported at exactly the version whose engine nest-ultrafast links. cron (M17b): its
/// patch releases change the DST search (4.4.1, 4.4.2), so exactly the releases whose
/// switches the runtime has.
const EXACT_PACKAGES: &[&str] = &["@prisma/client", "cron"];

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
        "async (v) => {{ const {{ PACKAGES, PENDING_PACKAGES }} = await import({:?}); return [...PACKAGES, ...PACKAGES.flatMap((p) => Object.values(p.strategies ?? {{}})), v.NEST_CORE, v.VALIDATION_PIPE, v.CLASS_SERIALIZER, v.FILE_TYPE_VALIDATOR, ...PENDING_PACKAGES].map((p) => [p.specifier, p.versions ?? null, (p.runtime ?? []).map(([name, spec]) => [name, spec])]) }}",
        format!("file://{}", packages.display())
    ));
    let specs = specs.as_array().unwrap();
    assert_eq!(
        specs.len(),
        26,
        "eleven packages, typeorm (whose `DataSource` @nestjs/typeorm provides), @prisma/client, cron and luxon (M17b), zod and valibot (M21), hbs (M22), two passport strategies, Nest core, three Nest classes and the two packages still pending (M17)"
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
            // A list of ranges: any of them (typeorm's two majors); or a list of exact
            // pins (cron's releases).
            if let Some(specs) = dep[1].as_array() {
                let mut exact = false;
                for spec in specs {
                    let spec = spec.as_str().unwrap();
                    if is_tested_range(spec) {
                        continue;
                    }
                    assert!(
                        EXACT_PINS.contains(&name)
                            && !spec.starts_with(">=")
                            && version_matches(spec, spec),
                        "{specifier} runs {name} {spec}: a tested range, or a documented exact pin"
                    );
                    exact = true;
                }
                if exact {
                    pinned.push(name);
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
    pinned.sort_unstable();
    assert_eq!(pinned, EXACT_PINS);
}
