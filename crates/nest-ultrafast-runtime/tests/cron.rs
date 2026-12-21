//! cron 4.4.0's `CronTime` and the zone arithmetic of luxon 3.7 it uses
//! (`packages::schedule::{cron, zone}`) checked against the real packages in a Node.js
//! process (`tests/cron/oracle.mjs`):
//!
//! - `cron_matches_node`: over 100,000 generated cases of an expression, a zone and a start
//!   (every corpus and `CronExpression` expression; random and fuzzed expressions with
//!   aliases, presets, odd whitespace and case mappings; starts around every DST change of
//!   2015-2036 in zones with 30-minute, 45-minute, two-hour, negative and midnight changes;
//!   case variants of names, fixed `UTC±h:mm` names, `utcOffset`s, invalid zones): cron's
//!   error message or parsed fields, then three next fire instants chained from the start;
//! - `zones_match_node`: cron's verdict on every bundled zone name, its case variants and
//!   ICU's own ids, and luxon's offsets of every bundled zone at each transition of
//!   1970-2100 and on a grid;
//! - `system_zone_matches_node`: jobs without a zone under several `TZ` values;
//! - `tzdata_is_the_oracle_node_s`: the bundled tz release equals `process.versions.tz`.
//!
//! Needs `node` on PATH (run it under Node 26.15.0 and 22.24.0) and cron 4.4.0 with luxon
//! 3.7.x: the repository's `node_modules`, else the cached sample 27-scheduling. Without
//! them the cron tests print why and pass; the tzdata test passes without Node.
#![cfg(feature = "schedule")]

use std::{
    io::{ErrorKind, Write},
    process::{Command, Stdio},
    sync::{Mutex, PoisonError},
};

use nest_ultrafast_runtime::{
    env,
    packages::schedule::{
        cron::CronTime,
        zone::{self, INVALID_TIMEZONE, INVALID_UTC_OFFSET, Zone},
    },
};
use serde_json::{Value as Json, json};

/// Tests that read or set `TZ` (the process zone) run one at a time.
static TZ: Mutex<()> = Mutex::new(());

/// The oracle's answer. cron 4.4.0 and luxon 3.7.x are installed at the repository root
/// since difftest apps depend on @nestjs/schedule (`npm ci`), so an oracle that finds no
/// such cron fails the test instead of skipping it. (`Option` stays for the callers.)
fn oracle(mode: &str, input: &Json, tz: &str) -> Option<Json> {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/cron/oracle.mjs");
    let mut child = Command::new("node")
        .arg(script)
        .arg(mode)
        .env("TZ", tz)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("run node");
    // Without cron installed the oracle prints its `skip` answer and exits before it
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
        panic!("the cron oracle cannot run: {why} (run `npm ci` at the repository root)");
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

/// `sendAt()` and then `getNextDateFrom()` chained, as the oracle runs them.
fn dates(ct: &CronTime, now: f64, chain: usize) -> Json {
    let mut dates = Vec::new();
    let mut at = ct.next_after(now);
    dates.push(instant(at));
    while !at.is_nan() && dates.len() < chain {
        at = ct.next_from(at, now);
        dates.push(instant(at));
    }
    Json::Array(dates)
}

fn number(value: &Json) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

/// This port's answer for one case, in the oracle's shape; `None` when the zone is refused.
fn port(expr: &str, zone: &Json, now: f64, chain: usize) -> Option<Json> {
    if let Some(name) = zone.get("name").and_then(Json::as_str) {
        let zone = match Zone::named(name) {
            Ok(zone) => zone,
            Err(message) if message == INVALID_TIMEZONE => return Some(json!([message])),
            Err(_) => return None,
        };
        return Some(match CronTime::parse(expr, zone) {
            Err(message) => json!([message]),
            Ok(ct) => json!([null, hex_sets(&ct), dates(&ct, now, chain)]),
        });
    }
    let minutes: f64 = zone["offset"].as_str().unwrap().parse().unwrap();
    let zone = Zone::utc_offset(minutes);
    // cron parses in its constructor and spells the offset's zone later, in `sendAt()`.
    let parse_zone = zone
        .clone()
        .unwrap_or_else(|_| Zone::utc_offset(0.0).unwrap());
    Some(match CronTime::parse(expr, parse_zone) {
        Err(message) => json!([message]),
        Ok(ct) => match zone {
            Err(message) => json!([null, hex_sets(&ct), message]),
            Ok(zone) => {
                let ct = CronTime::parse(expr, zone).unwrap();
                json!([null, hex_sets(&ct), dates(&ct, now, chain)])
            }
        },
    })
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

fn compare(cases: &[Json], exprs: &[Json], zones: &[Json], chain: usize) -> Tally {
    let mut tally = Tally::default();
    for case in cases {
        let case = case.as_array().unwrap();
        let expr = exprs[case[0].as_u64().unwrap() as usize].as_str().unwrap();
        let zone = &zones[case[1].as_u64().unwrap() as usize];
        let now = number(&case[2]);
        let node = Json::Array(case[3..].to_vec());
        let Some(ours) = port(expr, zone, now, chain) else {
            tally.refused.insert(zone.to_string());
            continue;
        };
        match (&node[0], &node[2]) {
            (_, Json::Array(list)) => tally.instants += list.len(),
            (Json::String(message), _) | (_, Json::String(message)) => {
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
            _ => {}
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

#[test]
fn cron_matches_node() {
    let _tz = TZ.lock().unwrap_or_else(PoisonError::into_inner);
    // The process zone bounds the search (8 years from now, in that zone).
    env::set("TZ", "America/New_York");
    let Some(answer) = oracle("cases", &Json::Null, "America/New_York") else {
        return;
    };
    let exprs = answer["exprs"].as_array().unwrap();
    let zones = answer["zones"].as_array().unwrap();
    let cases = answer["cases"].as_array().unwrap();
    let chain = answer["chain"].as_u64().unwrap() as usize;
    // Compared on every core: one tally per chunk, merged in case order.
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let tallies: Vec<Tally> = std::thread::scope(|scope| {
        cases
            .chunks(cases.len().div_ceil(threads).max(1))
            .map(|chunk| scope.spawn(move || compare(chunk, exprs, zones, chain)))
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
        "{mismatched} cases differ, among them:\n{}",
        mismatches
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(cases.len() >= 100_000, "only {} cases", cases.len());
    // Only names Node accepts but this runtime does not reproduce are refused.
    assert_eq!(
        refused.into_iter().collect::<Vec<_>>(),
        ["{\"name\":\"+09:00\"}", "{\"name\":\"PST\"}"]
    );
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
    let Some(answer) = oracle("zones", &input, "Asia/Seoul") else {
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
        let Some(answer) = oracle("system", &input, tz) else {
            return;
        };
        let mut results = answer["results"].as_array().unwrap().iter();
        let mut compared = 0;
        for expr in exprs {
            let ct = CronTime::parse(expr, zone.clone()).unwrap();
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
