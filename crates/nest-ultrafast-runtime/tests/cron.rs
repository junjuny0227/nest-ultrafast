//! cron 4.4's `CronTime` and the parts of luxon 3.7 it uses
//! (`packages::schedule::{cron, zone, datetime}`) checked against the real packages in a
//! Node.js process (`tests/cron/oracle.mjs`):
//!
//! - `cron_matches_node`: over 150,000 generated cases of an expression, a zone and a start
//!   (every corpus and `CronExpression` expression; random and fuzzed expressions with
//!   aliases, presets, odd whitespace and case mappings; starts around every DST change of
//!   2015-2036 in zones with 30-minute, 45-minute, two-hour, negative and midnight changes;
//!   case variants of names, fixed `UTC±h:mm` names, `utcOffset`s, invalid zones;
//!   expressions that never fire): the root copy's error message or parsed fields, three next
//!   fire instants chained from the start (or the error's message), the first one's
//!   `toISO()`, and (for an eighth of the DST, random and fuzzed cases, all others)
//!   `getNextDateFrom(new Date(start))` without and with the zone's name;
//! - `releases_match_node`: a third of the DST cases (where the releases differ) and the
//!   8-year ones against cron 4.4.1 and 4.4.2 with their [`CronRelease`] switches;
//! - `releases_match_node_on_a_grid`: every 6 hours of 2026 in 12 zones with DST x 10
//!   expressions against all three releases, each with its switches, and every other
//!   release's switches must disagree somewhere (so each switch is exercised);
//! - `constructor_errors_match_node`, `datetimes_print_as_luxon_does`,
//!   `default_zone_is_icu_s`: `new CronTime(...)`'s errors, `sendAt()`'s 8-year text, luxon's
//!   `toISO()` and friends, and the zone and name a zoneless `CronTime` gets for every
//!   bundled `TZ`;
//! - `zones_match_node`: cron's verdict on every bundled zone name, its case variants and
//!   ICU's own ids, and luxon's offsets of every bundled zone at each transition of
//!   1970-2100 and on a grid;
//! - `system_zone_matches_node`: jobs without a zone under several `TZ` values;
//! - `tzdata_is_the_oracle_node_s`: the bundled tz release equals `process.versions.tz`.
//!
//! Needs `node` on PATH (run it under Node 26.15.0 and 22.24.0) and the cron copies with
//! luxon 3.7.x: cron 4.4.0 as `cron` in the repository's `node_modules` (else the cached
//! sample 27-scheduling; a floor drift run may pin 4.4.1 or 4.4.2 there, and the root copy is
//! then compared with that release's switches: [`root_release`]), 4.4.1 and 4.4.2 as the npm
//! aliases `cron-4.4.1` and
//! `cron-4.4.2` there or in the `node_modules` directory `NEST_ULTRAFAST_CRON_COPIES`
//! names. A missing copy fails its tests when the repository's `package.json` depends on
//! it (all three today), else they print why and pass; the tzdata test passes without
//! Node.
#![cfg(feature = "schedule")]

use std::{
    io::{ErrorKind, Write},
    process::{Command, Stdio},
    sync::{Mutex, OnceLock, PoisonError},
};

use nest_ultrafast_runtime::{
    env,
    packages::schedule::{
        cron::{CronProblem, CronRelease, CronTime},
        datetime::{DateTime, INVALID},
        zone::{self, INVALID_TIMEZONE, INVALID_UTC_OFFSET, Zone},
    },
};
use serde_json::{Value as Json, json};

/// Tests that read or set `TZ` (the process zone) run one at a time.
static TZ: Mutex<()> = Mutex::new(());

/// The cron copies of the oracle and the releases they are: the root copy is
/// [`root_release`], `None` when it is not installed and not required.
fn copies() -> [(&'static str, Option<CronRelease>); 3] {
    [
        ("cron", root_release()),
        ("cron-4.4.1", Some(CronRelease::V4_4_1)),
        ("cron-4.4.2", Some(CronRelease::V4_4_2)),
    ]
}

/// The release of the root `cron` copy, as the oracle finds it: 4.4.0, the one
/// @nestjs/schedule pins, or 4.4.1 or 4.4.2 where a floor drift run pins one there (the
/// aliases still give the other two). Any other version fails (or skips when the copy is
/// not required) in [`oracle`]; `None` when it skips.
fn root_release() -> Option<CronRelease> {
    static RELEASE: OnceLock<Option<CronRelease>> = OnceLock::new();
    *RELEASE.get_or_init(|| {
        let answer = oracle(&["release"], &Json::Null, "UTC")?;
        Some(match answer["cron"].as_str() {
            Some("4.4.0") => CronRelease::V4_4_0,
            Some("4.4.1") => CronRelease::V4_4_1,
            Some("4.4.2") => CronRelease::V4_4_2,
            other => panic!("the oracle's root cron is {other:?}"),
        })
    })
}

/// Whether a missing cron copy fails the tests: each one the root `package.json` depends
/// on (cron 4.4.0, the release @nestjs/schedule pins, and the aliases), installed by
/// `npm ci`.
fn required(copy: &str) -> bool {
    let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/../../package.json");
    let manifest: Json = serde_json::from_str(&std::fs::read_to_string(manifest).unwrap()).unwrap();
    ["dependencies", "devDependencies"]
        .iter()
        .any(|deps| manifest[deps].get(copy).is_some())
}

/// The oracle's answer for `node oracle.mjs <args>`; `None` (with the reason printed) when
/// the copy it needs is not installed and not required.
fn oracle(args: &[&str], input: &Json, tz: &str) -> Option<Json> {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/cron/oracle.mjs");
    let mut child = Command::new("node")
        .arg(script)
        .args(args)
        .env("TZ", tz)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("run node");
    // Without the copy installed the oracle prints its `skip` answer and exits before it
    // reads the input, so a large input can meet a closed pipe.
    match child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
    {
        Err(error) if error.kind() == ErrorKind::BrokenPipe => {}
        written => written.unwrap(),
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "node failed");
    let answer: Json = serde_json::from_slice(&output.stdout).expect("node prints JSON");
    if let Some(why) = answer.get("skip") {
        let copy = args.get(1).copied().unwrap_or("cron");
        assert!(
            !required(copy),
            "the cron oracle cannot run: {why} (run `npm ci` at the repository root)"
        );
        eprintln!("skipped {args:?}: {why} (the repository does not depend on {copy} yet)");
        return None;
    }
    Some(answer)
}

fn hex_sets(ct: &CronTime) -> Json {
    json!(
        ct.field_sets()
            .iter()
            .map(|set| format!("{set:x}"))
            .collect::<Vec<_>>()
    )
}

/// An instant as Node prints it: integral milliseconds, or null for NaN.
fn instant(ms: f64) -> Json {
    if ms.is_nan() {
        Json::Null
    } else {
        assert_eq!(ms.fract(), 0.0, "fractional instant {ms}");
        json!(ms as i64)
    }
}

/// A number as `JSON.stringify` writes it (integers without a fraction, NaN as null).
fn js_number(n: f64) -> Json {
    if n.is_nan() {
        Json::Null
    } else if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
        json!(n as i64)
    } else {
        json!(n)
    }
}

fn number(value: &Json) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

/// A `DateTime` result as the oracle writes it: `[ms, toISO()]` or the error's message;
/// `None` when refused.
fn dated(result: Result<DateTime, CronProblem>) -> Option<Json> {
    match result {
        Ok(date) => Some(json!([instant(date.to_millis()), date.to_iso()])),
        Err(CronProblem::Refused(_)) => None,
        Err(problem) => Some(json!(problem.message())),
    }
}

/// This port's answer for one case, in the oracle's shape (`extras`: with the starts from
/// a `Date`); `None` when a zone is refused.
fn port(
    expr: &str,
    zone: &Json,
    now: f64,
    chain: usize,
    release: CronRelease,
    extras: bool,
) -> Option<Json> {
    let name = zone.get("name").and_then(Json::as_str);
    let made = match name {
        Some(name) => CronTime::new(expr, Some(name), None, release),
        None => {
            let minutes: f64 = zone["offset"].as_str().unwrap().parse().unwrap();
            CronTime::new(expr, None, Some(minutes), release)
        }
    };
    let ct = match made {
        Ok(ct) => ct,
        Err(CronProblem::Refused(_)) => return None,
        Err(problem) => return Some(json!([problem.message()])),
    };
    let sets = hex_sets(&ct);
    let first = match ct.send_at(now) {
        Ok(first) => first,
        Err(CronProblem::Refused(_)) => return None,
        Err(CronProblem::Cron(message)) if message == INVALID_UTC_OFFSET => {
            return Some(json!([null, sets, message]));
        }
        Err(problem) => return Some(json!([null, sets, [problem.message()], null, null, null])),
    };
    let iso = first.to_iso();
    let mut dates = vec![instant(first.to_millis())];
    let mut date = first;
    while dates.len() < chain {
        match ct.get_next_date_from(&date, None, now) {
            Ok(next) => {
                dates.push(instant(next.to_millis()));
                date = next;
            }
            Err(CronProblem::Refused(_)) => return None,
            Err(problem) => {
                dates.push(json!(problem.message()));
                break;
            }
        }
    }
    if !extras {
        return Some(json!([null, sets, dates, iso, null, null]));
    }
    let start = DateTime::from_js_date(now).unwrap();
    let from_date = dated(ct.get_next_date_from(&start, None, now))?;
    let in_zone = match name {
        Some(name) => dated(ct.get_next_date_from(&start, Some(name), now))?,
        None => Json::Null,
    };
    Some(json!([null, sets, dates, iso, from_date, in_zone]))
}

/// What one chunk of the generated cases showed.
#[derive(Default)]
struct Tally {
    refused: std::collections::BTreeSet<String>,
    messages: std::collections::BTreeMap<String, usize>,
    mismatches: Vec<String>,
    mismatched: usize,
    errors: usize,
    instants: usize,
}

fn compare(
    cases: &[Json],
    exprs: &[Json],
    zones: &[Json],
    chain: usize,
    release: CronRelease,
) -> Tally {
    let mut tally = Tally::default();
    for case in cases {
        let case = case.as_array().unwrap();
        let expr = exprs[case[0].as_u64().unwrap() as usize].as_str().unwrap();
        let zone = &zones[case[1].as_u64().unwrap() as usize];
        let now = number(&case[2]);
        let node = Json::Array(case[3..].to_vec());
        // The oracle leaves the starts from a `Date` out of most cases (null).
        let extras = node.get(4).is_some_and(|from_date| !from_date.is_null());
        let Some(ours) = port(expr, zone, now, chain, release, extras) else {
            tally.refused.insert(zone.to_string());
            continue;
        };
        let mut errors = Vec::new();
        match (&node[0], &node[2]) {
            (Json::String(message), _) | (_, Json::String(message)) => errors.push(message),
            (_, Json::Array(list)) => {
                for date in list {
                    match date {
                        Json::String(message) => errors.push(message),
                        _ => tally.instants += 1,
                    }
                }
            }
            _ => {}
        }
        for message in errors {
            tally.errors += 1;
            // The kind of message: cron's text without what it quotes.
            let mut kind = String::new();
            let mut depth = 0;
            for c in message.split(": ").next().unwrap_or_default().chars() {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ if depth == 0 => kind.push(c),
                    _ => {}
                }
            }
            *tally.messages.entry(kind).or_default() += 1;
        }
        if ours != node {
            tally.mismatched += 1;
        }
        if ours != node && tally.mismatches.len() < 20 {
            tally.mismatches.push(format!(
                "{expr:?} in {zone} from {now}:\n  node {node}\n  port {ours}"
            ));
        }
    }
    tally
}

/// Compares the generated cases (of `kinds`, all when `None`) of one cron copy with this
/// port behaving as its release; the refused zones, or `None` when the copy is skipped.
fn check_cases(
    copy: &str,
    release: CronRelease,
    kinds: Option<&str>,
) -> Option<std::collections::BTreeSet<String>> {
    // The process zone bounds the search (8 years from now, in that zone).
    env::set("TZ", "America/New_York");
    let mut args = vec!["cases", copy];
    args.extend(kinds);
    let answer = oracle(&args, &Json::Null, "America/New_York")?;
    let exprs = answer["exprs"].as_array().unwrap();
    let zones = answer["zones"].as_array().unwrap();
    let cases = answer["cases"].as_array().unwrap();
    let chain = answer["chain"].as_u64().unwrap() as usize;
    // Compared on every core: one tally per chunk, merged in case order.
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let tallies: Vec<Tally> = std::thread::scope(|scope| {
        cases
            .chunks(cases.len().div_ceil(threads).max(1))
            .map(|chunk| scope.spawn(move || compare(chunk, exprs, zones, chain, release)))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect()
    });
    let mut all = Tally::default();
    for tally in tallies {
        all.refused.extend(tally.refused);
        for (kind, n) in tally.messages {
            *all.messages.entry(kind).or_default() += n;
        }
        all.mismatches.extend(tally.mismatches);
        all.mismatched += tally.mismatched;
        all.errors += tally.errors;
        all.instants += tally.instants;
    }
    let Tally {
        refused,
        messages,
        mismatches,
        mismatched,
        errors,
        instants,
    } = all;
    eprintln!(
        "{} cases ({}) under Node {} (tz {}, cron {}, luxon {}): {instants} instants, {errors} errors {messages:?}; refused zones {refused:?}",
        cases.len(),
        answer["kinds"],
        answer["node"],
        answer["tz"],
        answer["cron"],
        answer["luxon"],
    );
    assert!(
        mismatched == 0,
        "{mismatched} cases of {copy} differ, among them:\n{}",
        mismatches
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    Some(refused)
}

#[test]
fn cron_matches_node() {
    let _tz = TZ.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(release) = root_release() else {
        return;
    };
    let Some(refused) = check_cases("cron", release, None) else {
        return;
    };
    // Only names Node accepts but this runtime does not reproduce are refused.
    assert_eq!(
        refused.into_iter().collect::<Vec<_>>(),
        ["{\"name\":\"+09:00\"}", "{\"name\":\"PST\"}"]
    );
}

#[test]
fn releases_match_node() {
    let _tz = TZ.lock().unwrap_or_else(PoisonError::into_inner);
    for (copy, release) in &copies()[1..] {
        check_cases(copy, release.unwrap(), Some("dst/3,bound,never"));
    }
}

#[test]
fn releases_match_node_on_a_grid() {
    // The next fire instants of the grid under each release's switches, by zone and
    // expression.
    let port_grid = |answer: &Json, release: CronRelease| -> Vec<Vec<Json>> {
        let zones = answer["zones"].as_array().unwrap();
        let exprs = answer["exprs"].as_array().unwrap();
        let starts = answer["starts"].as_array().unwrap();
        let (from, step, to) = (number(&starts[0]), number(&starts[1]), number(&starts[2]));
        let pairs: Vec<(&str, &str)> = zones
            .iter()
            .flat_map(|zone| {
                exprs
                    .iter()
                    .map(move |expr| (zone.as_str().unwrap(), expr.as_str().unwrap()))
            })
            .collect();
        std::thread::scope(|scope| {
            pairs
                .iter()
                .map(|&(zone, expr)| {
                    scope.spawn(move || {
                        let ct = CronTime::new(expr, Some(zone), None, release).unwrap();
                        let mut instants = Vec::new();
                        let mut now = from;
                        while now < to {
                            instants.push(match ct.send_at(now) {
                                Ok(date) => instant(date.to_millis()),
                                Err(problem) => {
                                    assert!(
                                        !matches!(problem, CronProblem::Refused(_)),
                                        "{problem:?}"
                                    );
                                    Json::Null
                                }
                            });
                            now += step;
                        }
                        instants
                    })
                })
                .collect::<Vec<_>>()
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .collect()
        })
    };
    let mut ports: Vec<Option<Vec<Vec<Json>>>> = vec![None, None, None];
    let releases = [
        CronRelease::V4_4_0,
        CronRelease::V4_4_1,
        CronRelease::V4_4_2,
    ];
    for (copy, release) in copies() {
        let Some(release) = release else {
            continue;
        };
        let Some(answer) = oracle(&["grid", copy], &Json::Null, "UTC") else {
            continue;
        };
        let node: Vec<&Vec<Json>> = answer["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_array().unwrap())
            .collect();
        let cases: usize = node.iter().map(|r| r.len()).sum();
        let mut differences = Vec::new();
        for (i, other) in releases.iter().enumerate() {
            let ours = ports[i].get_or_insert_with(|| port_grid(&answer, *other));
            let mut differ = 0;
            let mut shown = Vec::new();
            for (pair, (node, ours)) in node.iter().zip(ours.iter()).enumerate() {
                for (k, (n, o)) in node.iter().zip(ours).enumerate() {
                    if n != o {
                        differ += 1;
                        if shown.len() < 10 {
                            shown.push(format!("pair {pair} start {k}: node {n}, port {o}"));
                        }
                    }
                }
            }
            if *other == release {
                assert!(
                    differ == 0,
                    "{differ} of {cases} grid cases of {copy} differ:\n{}",
                    shown.join("\n")
                );
            } else {
                // Every switch decides some grid case.
                assert!(
                    differ > 0,
                    "{copy} agrees with the switches of {other:?} everywhere"
                );
            }
            differences.push(differ);
        }
        eprintln!(
            "grid of {copy} ({cases} cases, Node {}): port as 4.4.0/4.4.1/4.4.2 differs in {differences:?}",
            answer["node"]
        );
    }
}

#[test]
fn constructor_errors_match_node() {
    let _tz = TZ.lock().unwrap_or_else(PoisonError::into_inner);
    let now = 1_766_362_201_098.0; // 2026-12-22T00:10:01.098Z
    let cases = json!([
        ["0 9 * * *", "UTC", 0],
        ["0 9 * * *", "", 60],
        ["0 9 * * *", "", null],
        ["0 9 * * *", "Mars/Olympus", 5],
        ["0 9 * * *", "Mars/Olympus", null],
        ["61 9 * * *", "Mars/Olympus", null],
        ["61 9 * * *", "PST", null],
        ["61 * * * * *", null, null],
        ["0 9 * * * * *", null, null],
        ["0 9 * * *", null, 6000],
        ["0 9 * * *", null, 90.5],
        ["0 9 * * *", null, -0.0],
        ["0 9 * * *", null, 540],
        ["0 9 * * *", null, null],
        ["0 9 * * *", "local", null],
        ["0 9 * * *", "UTC", null],
        ["0 9 * * *", "Etc/UTC", null],
        ["0 9 * * *", "utc+00:00", null],
        ["0 9 * * *", "asia/seoul", null],
        ["@daily", "Asia/Seoul", null],
        ["0 0 30 2 *", null, null],
        ["0 0 30 2 *", "Asia/Seoul", null],
        ["0 0 30 2 *", "asia/seoul", null],
        ["0 0 30 2 *", "UTC", null],
        ["0 0 30 2 *", "Etc/UTC", null],
        ["0 0 30 2 *", "local", null],
        ["0 0 30 2 *", "UTC+9", null],
        ["0 0 30 FEB *", null, 540],
        ["0 0 30 2 *", null, -90],
        ["0 0 30 2 *", null, 0],
        ["0 0 31 4 *", "America/St_Johns", null]
    ]);
    for tz in [
        "America/New_York",
        "Asia/Kolkata",
        "UTC",
        "Etc/UTC",
        "Asia/Seoul",
    ] {
        env::set("TZ", tz);
        let input = json!({ "now": now, "cases": cases });
        let Some(answer) = oracle(&["ctor"], &input, tz) else {
            return;
        };
        let release = root_release().unwrap();
        let mut mismatches = Vec::new();
        for ((case, node), valid) in cases
            .as_array()
            .unwrap()
            .iter()
            .zip(answer["results"].as_array().unwrap())
            .zip(answer["valid"].as_array().unwrap())
        {
            let source = case[0].as_str().unwrap();
            let ours = match CronTime::new(source, case[1].as_str(), case[2].as_f64(), release) {
                Err(CronProblem::Exclusive) => {
                    json!([format!(
                        "ExclusiveParametersError Error: {}",
                        CronProblem::Exclusive.message()
                    )])
                }
                Err(CronProblem::Cron(message)) => json!([format!("CronError Error: {message}")]),
                Err(CronProblem::Refused(message)) => {
                    // Only a zone Node accepts is refused.
                    assert!(case[1] == "PST", "{case}: {message}");
                    continue;
                }
                Ok(ct) => match ct.send_at(now) {
                    Ok(date) => json!([null, date.to_iso()]),
                    Err(CronProblem::Cron(message)) => {
                        json!([null, format!("CronError: {message}")])
                    }
                    Err(problem) => panic!("{case}: {problem:?}"),
                },
            };
            if &ours != node {
                mismatches.push(format!("TZ={tz} {case}: node {node}, port {ours}"));
            }
            let ours = CronTime::validate(source).err();
            if json!(ours) != *valid {
                mismatches.push(format!("validate {source:?}: node {valid}, port {ours:?}"));
            }
        }
        assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
        eprintln!("TZ={tz}: {} constructions", cases.as_array().unwrap().len());
    }
    env::set("TZ", "UTC");
}

#[test]
fn datetimes_print_as_luxon_does() {
    let _tz = TZ.lock().unwrap_or_else(PoisonError::into_inner);
    // Fixed zones at any instant a Date has; IANA zones and the process zone over the
    // years cron reaches (1000-9999), around their transitions.
    let fixed = [
        "UTC",
        "utc",
        "GMT",
        "UTC+5",
        "UTC-0:30",
        "UTC+00:00",
        "utc-0",
        "UTC+14",
        "UTC-12:45",
    ];
    let iana = [
        "Etc/UTC",
        "Etc/GMT",
        "Asia/Seoul",
        "America/St_Johns",
        "Asia/Kathmandu",
        "America/New_York",
        "Europe/Dublin",
        "Africa/Monrovia",
        "Australia/Lord_Howe",
        "Pacific/Kiritimati",
        "Asia/Calcutta",
        "asia/seoul",
    ];
    let mut seed: u64 = 0x2026_1222;
    let mut random = |lo: f64, hi: f64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (lo + (seed >> 11) as f64 / (1u64 << 53) as f64 * (hi - lo)).floor()
    };
    let wide = [
        0.0,
        -1.0,
        1.0,
        999.0,
        -62_167_219_200_000.0,
        -62_167_219_200_001.0,
        253_402_300_799_999.0,
        253_402_300_800_000.0,
        8.64e15,
        -8.64e15,
        -30_610_224_000_000.0,
        f64::NAN,
    ];
    let mut items: Vec<(f64, Json)> = Vec::new();
    for name in fixed {
        for ms in wide {
            items.push((ms, json!({ "name": name })));
        }
        for _ in 0..40 {
            items.push((
                random(-30_610_224_000_000.0, 253_402_300_799_999.0),
                json!({ "name": name }),
            ));
        }
    }
    let year_1000 = -30_610_224_000_000.0;
    let year_9999 = 253_402_300_799_999.0;
    for name in iana {
        let zone = json!({ "name": name });
        items.push((f64::NAN, zone.clone()));
        for _ in 0..60 {
            items.push((random(year_1000, year_9999), zone.clone()));
        }
        for _ in 0..60 {
            items.push((
                random(-2_208_988_800_000.0, 4_102_444_800_000.0),
                zone.clone(),
            ));
        }
    }
    for tz in ["America/New_York", "Asia/Kolkata", "UTC", "Africa/Monrovia"] {
        env::set("TZ", tz);
        let mut items = items.clone();
        for _ in 0..80 {
            items.push((random(year_1000, year_9999), json!({ "system": true })));
        }
        for ms in [f64::NAN, 0.0, 1_766_362_201_098.0] {
            items.push((ms, json!({ "system": true })));
        }
        let input = json!({
            "items": items.iter().map(|(ms, zone)| json!([instant(*ms), zone])).collect::<Vec<_>>()
        });
        let Some(answer) = oracle(&["iso"], &input, tz) else {
            return;
        };
        let mut mismatches = Vec::new();
        for ((ms, zone), node) in items.iter().zip(answer["results"].as_array().unwrap()) {
            let zone_of = match zone.get("name").and_then(Json::as_str) {
                Some(name) => Zone::named(name).unwrap(),
                None => Zone::system().unwrap(),
            };
            let date = DateTime::from_millis(*ms, zone_of);
            let ours = json!([
                date.to_iso(),
                date.to_string(),
                date.to_json(),
                instant(date.to_millis()),
                instant(date.value_of()),
                instant(date.to_js_date().date_value().unwrap()),
                js_number(date.offset())
            ]);
            if &ours != node {
                mismatches.push(format!("TZ={tz} {ms} in {zone}: node {node}, port {ours}"));
            }
        }
        assert!(
            mismatches.is_empty(),
            "{} of {} differ:\n{}",
            mismatches.len(),
            items.len(),
            mismatches
                .iter()
                .take(30)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
        eprintln!("TZ={tz}: {} DateTimes", items.len());
    }
    assert_eq!(
        DateTime::from_millis(f64::NAN, Zone::utc()).to_string(),
        INVALID
    );
    env::set("TZ", "UTC");
}

#[test]
fn default_zone_is_icu_s() {
    let _tz = TZ.lock().unwrap_or_else(PoisonError::into_inner);
    // With TZ set to a name the host's zoneinfo lacks, V8 computes local times (the
    // 8-year error's `current Date`) in UTC while ICU still names the zone; the binary
    // reads its bundled database. Ubuntu 24.04 ships the `backward` links (CET, ROK,
    // W-SU, ...) in `tzdata-legacy`, which CI's runner does not install: on Linux only the
    // names whose /usr/share/zoneinfo file exists are compared
    // (docs/diagnostics.md#known-differences).
    let (names, skipped): (Vec<&str>, Vec<&str>) = jiff_tzdb::available().partition(|name| {
        !cfg!(target_os = "linux")
            || std::path::Path::new("/usr/share/zoneinfo")
                .join(name)
                .is_file()
    });
    if !skipped.is_empty() {
        eprintln!(
            "skipped {} zones the host's zoneinfo lacks: {}",
            skipped.len(),
            skipped.join(" ")
        );
    }
    let now = 1_766_362_201_098.0;
    let input = json!({ "names": names, "now": now });
    let Some(answer) = oracle(&["intl"], &input, "UTC") else {
        return;
    };
    let release = root_release().unwrap();
    let mut mismatches = Vec::new();
    let mut refused = Vec::new();
    for (name, node) in names.iter().zip(answer["results"].as_array().unwrap()) {
        env::set("TZ", name);
        if Zone::system().is_err() {
            refused.push(*name);
            continue;
        }
        let ct = CronTime::new("0 0 9 * * *", None, None, release).unwrap();
        let never = CronTime::new("0 0 0 30 2 *", None, None, release).unwrap();
        let ours = json!([
            node[0],
            ct.send_at(now).unwrap().to_iso(),
            never.send_at(now).unwrap_err().message()
        ]);
        if &ours != node {
            mismatches.push(format!("TZ={name}: node {node}, port {ours}"));
        }
    }
    env::set("TZ", "UTC");
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    let factory: Vec<&str> = names.iter().copied().filter(|n| *n == "Factory").collect();
    assert_eq!(refused, factory);
    eprintln!("{} process zones (Node {})", names.len(), answer["node"]);
}

/// Instants to compare a zone's offsets at: every transition of 1970-2100 (the second
/// before and the transition itself) and a 97-day grid.
fn offset_instants(name: &str) -> Vec<f64> {
    let (canonical, data) = jiff_tzdb::get(name).unwrap();
    let tz = jiff::tz::TimeZone::tzif(canonical, data).unwrap();
    let from = jiff::Timestamp::from_second(0).unwrap();
    let to = 4_102_444_800_000i64; // 2100-01-01
    let mut instants = Vec::new();
    for transition in tz.following(from) {
        let at = transition.timestamp().as_millisecond();
        if at >= to {
            break;
        }
        instants.extend([at as f64 - 1000.0, at as f64]);
    }
    let mut at = 0i64;
    while at < to {
        instants.push(at as f64 + 12_345.0);
        at += 97 * 86_400_000;
    }
    instants
}

#[test]
fn zones_match_node() {
    let bundled: Vec<&str> = jiff_tzdb::available().collect();
    let mut names: Vec<String> = Vec::new();
    for name in &bundled {
        names.extend([name.to_string(), name.to_lowercase(), name.to_uppercase()]);
    }
    // ICU's own ids (each id string in Node's ICU data that Intl accepts, minus tzdb's).
    for name in [
        "ACT",
        "AET",
        "AGT",
        "ART",
        "AST",
        "BET",
        "BST",
        "CAT",
        "CNT",
        "CST",
        "CTT",
        "EAT",
        "ECT",
        "IET",
        "IST",
        "JST",
        "MIT",
        "NET",
        "NST",
        "PLT",
        "PNT",
        "PRT",
        "PST",
        "SST",
        "VST",
        "pst",
        "Canada/East-Saskatchewan",
        "SystemV/AST4",
        "SystemV/AST4ADT",
        "SystemV/CST6",
        "SystemV/CST6CDT",
        "SystemV/EST5",
        "SystemV/EST5EDT",
        "SystemV/HST10",
        "SystemV/MST7",
        "SystemV/MST7MDT",
        "SystemV/PST8",
        "SystemV/PST8PDT",
        "SystemV/YST9",
        "SystemV/YST9YDT",
        "US/Pacific-New",
    ] {
        names.push(name.to_owned());
    }
    for name in [
        "",
        " ",
        "Mars/Olympus",
        "Etc/Unknown",
        "Asia/Seoul ",
        " Asia/Seoul",
        "Asia//Seoul",
        "+09:00",
        "-0530",
        "+09",
        "+24:00",
        "-00:00",
        "UTC+9",
        "utc-9:30",
        "UTC+09:00",
        "UTC+5:3",
        "UTC+100",
        "utc+",
        "GMT+9",
        "GMT+09:00",
        "Z",
        "utc",
        "GMT",
        "gmt",
        "UtC",
        "Etc/GMT+14",
        "Etc/GMT-14",
        "Asia/K\u{212a}olkata",
        "\u{130}stanbul",
        "Europe/\u{130}stanbul",
        "posixrules",
        "posix/Asia/Seoul",
    ] {
        names.push(name.to_owned());
    }
    let instants: serde_json::Map<String, Json> = bundled
        .iter()
        .filter(|name| **name != "Factory")
        .map(|name| (name.to_string(), json!(offset_instants(name))))
        .collect();
    let input = json!({ "names": names, "instants": instants });
    let Some(answer) = oracle(&["zones"], &input, "Asia/Seoul") else {
        return;
    };
    let mut mismatches = Vec::new();
    let mut refused = Vec::new();
    for (name, verdict) in names.iter().zip(answer["verdicts"].as_array().unwrap()) {
        let ours = match Zone::named(name) {
            Ok(_) => Json::Null,
            Err(message) if message == INVALID_TIMEZONE => json!(message),
            Err(_) => {
                // Refused: a name Node accepts, or an offset id (refused whole).
                refused.push(name.clone());
                if !name.starts_with(['+', '-']) && !verdict.is_null() {
                    mismatches.push(format!("{name:?}: refused, but node says {verdict}"));
                }
                continue;
            }
        };
        if &ours != verdict {
            mismatches.push(format!("{name:?}: node {verdict}, port {ours}"));
        }
    }
    let mut points = 0;
    for (name, offsets) in answer["offsets"].as_object().unwrap() {
        let zone = Zone::named(name).unwrap();
        let at = instants[name].as_array().unwrap();
        for (t, offset) in at.iter().zip(offsets.as_array().unwrap()) {
            points += 1;
            let (t, node) = (number(t), number(offset));
            let ours = zone.offset_at(t);
            if ours.to_bits() != node.to_bits() && mismatches.len() < 40 {
                mismatches.push(format!("{name} at {t}: node {node}, port {ours}"));
            }
        }
    }
    eprintln!(
        "{} names, {points} offsets under Node {} (tz {}); refused {refused:?}",
        names.len(),
        answer["node"],
        answer["tz"]
    );
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    assert_eq!(
        refused.len(),
        41 + 5,
        "refused: ICU's 41 own ids and the 5 offset ids"
    );
}

#[test]
fn system_zone_matches_node() {
    let _tz = TZ.lock().unwrap_or_else(PoisonError::into_inner);
    let exprs = [
        "* * * * *",
        "0 30 2 * * *",
        "0 0,30 1-3 * * *",
        "0 45 2 * * *",
        "0 0 0 * * *",
        "0 */15 * * * *",
        "0 0 0 29 2 *",
    ];
    for tz in [
        "Asia/Seoul",
        "America/New_York",
        "Europe/London",
        "Australia/Lord_Howe",
        ":Pacific/Chatham",
        "UTC",
        "Etc/GMT-14",
        "America/Sao_Paulo",
    ] {
        env::set("TZ", tz);
        let zone = Zone::system().unwrap_or_else(|e| panic!("TZ={tz}: {e}"));
        for spelling in ["local", "LOCAL", "System", "default"] {
            assert_eq!(Zone::named(spelling), Ok(zone.clone()), "{spelling}");
        }
        let name = tz.trim_start_matches(':');
        let mut starts: Vec<f64> = offset_instants(name)
            .into_iter()
            .filter(|t| (1_767_225_600_000.0..1_924_992_000_000.0).contains(t))
            .flat_map(|t| [t - 5_400_000.0, t - 1.0, t + 1_800_000.5])
            .collect();
        starts.push(1_766_300_000_123.0);
        let input = json!({ "exprs": exprs, "starts": starts });
        let Some(answer) = oracle(&["system"], &input, tz) else {
            return;
        };
        let release = root_release().unwrap();
        let mut results = answer["results"].as_array().unwrap().iter();
        let mut compared = 0;
        for expr in exprs {
            // cron's zone for no zone: the process zone by ICU's name for it.
            let ct = CronTime::parse(expr, Zone::cron_default().unwrap())
                .unwrap()
                .with_release(release);
            for &now in &starts {
                let node = results.next().unwrap();
                let ours = ct.next_after(now);
                let node = if node.is_string() {
                    f64::NAN
                } else {
                    number(node)
                };
                assert_eq!(
                    ours.to_bits(),
                    node.to_bits(),
                    "TZ={tz} {expr:?} from {now}: node {node}, port {ours}"
                );
                compared += 1;
            }
        }
        eprintln!("TZ={tz} ({}): {compared} instants", answer["zone"]);
    }
    // Zones ICU reads inconsistently (Node 26: `asia/seoul` runs at +09:00 while Intl names
    // no zone, so cron would run in UTC; unknown names run at +00:00) are refused.
    for tz in [
        "asia/seoul",
        "Foo/Bar",
        "",
        "PST",
        "Factory",
        "+09:00",
        "KST-9",
        "Asia/Seoul ",
    ] {
        env::set("TZ", tz);
        let refusal = Zone::system().expect_err(tz);
        assert!(
            refusal.starts_with("nest-ultrafast does not reproduce"),
            "{refusal}"
        );
        assert_ne!(refusal, INVALID_TIMEZONE);
    }
    env::set("TZ", "UTC");
}

#[test]
fn tzdata_is_the_oracle_node_s() {
    let output = match Command::new("node")
        .args(["-p", "process.versions.tz"])
        .output()
    {
        Ok(output) => output,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            eprintln!("skipped: no `node` on PATH to compare the tz data release with");
            return;
        }
        Err(error) => panic!("run node: {error}"),
    };
    assert!(output.status.success());
    let node = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        zone::tzdata_version(),
        Some(node.trim()),
        "jiff-tzdb's tz data must be the oracle Node's release"
    );
}

#[test]
fn utc_offsets_are_spelled_as_cron_does() {
    for (minutes, ok) in [
        (0.0, true),
        (-0.0, true),
        (-30.0, true),
        (5999.0, true),
        (-5999.0, true),
        (6000.0, false),
        (90.5, false),
        (f64::NAN, false),
        (f64::INFINITY, false),
    ] {
        let zone = Zone::utc_offset(minutes);
        assert_eq!(zone.is_ok(), ok, "{minutes}");
        if let Err(message) = zone {
            assert_eq!(message, INVALID_UTC_OFFSET);
        }
    }
}
