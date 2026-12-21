//! Constant folding of package options (`frontend/lib/packages/values.mjs`, `literal()`
//! with `{ fold: true }`): every folded value is compared with what Node computes for the
//! same source, every form it does not fold is a located Problem, and without the option
//! the same expressions stay Problems, as before.

use std::{path::Path, process::Command};

/// @nestjs/throttler 6.8.0's `dist/utilities.js` and `.d.ts` (6.6.0 and 6.7.1 are the
/// same), as the package's entry point.
const THROTTLER_JS: &str = r#""use strict";
Object.defineProperty(exports, "__esModule", { value: true });
exports.weeks = exports.days = exports.hours = exports.minutes = exports.seconds = void 0;
const seconds = (howMany) => howMany * 1000;
exports.seconds = seconds;
const minutes = (howMany) => 60 * howMany * (0, exports.seconds)(1);
exports.minutes = minutes;
const hours = (howMany) => 60 * howMany * (0, exports.minutes)(1);
exports.hours = hours;
const days = (howMany) => 24 * howMany * (0, exports.hours)(1);
exports.days = days;
const weeks = (howMany) => 7 * howMany * (0, exports.days)(1);
exports.weeks = weeks;
"#;

const THROTTLER_TYPES: &str = "export declare const seconds: (howMany: number) => number;
export declare const minutes: (howMany: number) => number;
export declare const hours: (howMany: number) => number;
export declare const days: (howMany: number) => number;
export declare const weeks: (howMany: number) => number;
";

/// Three members of @nestjs/schedule 12.0.4's `CronExpression` (its `.d.ts` and its
/// JavaScript hold the same 83 values).
const SCHEDULE_JS: &str = r#""use strict";
Object.defineProperty(exports, "__esModule", { value: true });
var CronExpression;
(function (CronExpression) {
    CronExpression["EVERY_SECOND"] = "* * * * * *";
    CronExpression["EVERY_MINUTE"] = "*/1 * * * *";
    CronExpression["EVERY_HOUR"] = "0 0-23/1 * * *";
})(CronExpression || (exports.CronExpression = CronExpression = {}));
"#;

const SCHEDULE_TYPES: &str = r#"export declare enum CronExpression {
    EVERY_SECOND = "* * * * * *",
    EVERY_MINUTE = "*/1 * * * *",
    EVERY_HOUR = "0 0-23/1 * * *"
}
"#;

/// `ok_*` fold to Node's value; `bad_*` are Problems whose message contains the text
/// after `//`.
const CASES: &str = r#"import { seconds, minutes, hours, days, weeks } from '@nestjs/throttler';
import * as throttler from '@nestjs/throttler';
import { CronExpression } from '@nestjs/schedule';

const MINUTE = 60_000;
const LAST_HOUR = 22;
const NAME = 'nightly';
enum Unit { A = 2, B = A * 3, S = 'x' }
enum Computed { X = 'abc'.length }
const BASE = { ttl: MINUTE, limit: 3 };
const RATE_LIMITS = { login: { default: { limit: 10, ttl: MINUTE } }, ...{ extra: 1 }, short: BASE, 5: 'five', limit: 1, ...BASE };
const CRON = { daily: CronExpression.EVERY_HOUR, fn() { return 1; }, get g() { return 2; } };
let mutable = 3;
const seconds2 = (n: number) => n * 1000;

export const ok_mul = 15 * 60_000;
export const ok_mul_const = 60 * MINUTE;
export const ok_mul_float = 0.1 * 3;
export const ok_add = 1 + 2 * 3;
export const ok_add_float = 0.1 + 0.2;
export const ok_add_strings = '0 ' + LAST_HOUR + ' * * *';
export const ok_enum_app = Unit.B;
export const ok_enum_keyed = Unit['S'];
export const ok_enum_package = CronExpression.EVERY_MINUTE;
export const ok_object = RATE_LIMITS.login;
export const ok_object_deep = RATE_LIMITS.login.default.ttl;
export const ok_object_keyed = RATE_LIMITS['short'];
export const ok_object_spread = RATE_LIMITS.extra;
export const ok_object_spread_last = RATE_LIMITS.limit;
export const ok_object_numeric = RATE_LIMITS[5];
export const ok_object_enum = CRON.daily;
export const ok_template = `0 8-${LAST_HOUR} 1 * *`;
export const ok_template_parts = `${NAME}-${Unit.A * 1.5}-${CronExpression.EVERY_SECOND}`;
export const ok_seconds = seconds(30);
export const ok_minutes = minutes(1.5);
export const ok_hours = hours(2);
export const ok_days = days(0.1);
export const ok_weeks = weeks(3);
export const ok_namespace = throttler.minutes(7);
export const ok_nested = { short: { ttl: seconds(1), limit: 3 * 2 }, list: [minutes(1) + 1, `${CronExpression.EVERY_SECOND}`] };

export const bad_mul_string = (NAME as any) * 2; // `*` takes numbers only here
export const bad_let = mutable * 2; // `mutable` is not a literal
export const bad_div = MINUTE / 2; // `MINUTE / 2` is not a literal
export const bad_enum_computed = Computed.X; // whose value is computed while the application runs
export const bad_missing = (RATE_LIMITS as any).nope; // is not a property this object literal has
export const bad_method = CRON.fn; // `CRON.fn` cannot be read at build time: it is a method or accessor
export const bad_getter = CRON.g; // `CRON.g` cannot be read at build time: it is a method or accessor
export const bad_proto = (CRON as any).__proto__; // `__proto__` is not read as a property here
export const bad_nested_method = (CRON as any).fn.x; // `(CRON as any).fn.x` cannot be read at build time: it is a method or accessor
export const bad_local_seconds = seconds2(3); // `seconds2(3)` is not a literal
export const bad_seconds_string = seconds('3' as any); // `seconds()` takes a number here
export const bad_seconds_extra = (seconds as any)(1, 2); // `seconds()` takes one number here
export const bad_template_object = `${BASE}`; // a template string takes strings and numbers only here
export const bad_add_boolean = 1 + (true as any); // `+` takes numbers and strings only here
"#;

/// Runs in Node: folds every case with `literal()` and computes the same source with Node.
const SCRIPT: &str = r#"
const { createRequire } = await import('node:module');
const { isDeepStrictEqual } = await import('node:util');
const fs = await import('node:fs');
const path = await import('node:path');
const values = await import(__VALUES_URL__);
const ts = createRequire(__VALUES_PATH__)('typescript');
const file = path.join(__DIR__, 'src', 'cases.ts');
const source = fs.readFileSync(file, 'utf8');
const js = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText;
fs.writeFileSync(path.join(__DIR__, 'src', 'cases.cjs'), js);
const node = createRequire(file)('./cases.cjs');
const program = ts.createProgram([file], { strict: true, noEmit: true, target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext, moduleResolution: ts.ModuleResolutionKind.Bundler });
const project = { program, checker: program.getTypeChecker(), appDir: __DIR__ };
const out = [];
for (const statement of program.getSourceFile(file).statements) {
  if (!ts.isVariableStatement(statement)) continue;
  const [declaration] = statement.declarationList.declarations;
  const name = declaration.name.text;
  if (!/^(ok|bad)_/.test(name)) continue;
  const show = (v) => v instanceof values.Problem ? { problem: v.message, inside: v.node.pos >= declaration.initializer.pos && v.node.end <= declaration.initializer.end } : { value: v };
  const folded = values.literal(project, declaration.initializer, { fold: true });
  const plain = values.literal(project, declaration.initializer);
  out.push({ name, folded: show(folded), plainIsProblem: plain instanceof values.Problem, sameAsNode: !(folded instanceof values.Problem) && isDeepStrictEqual(folded, node[name]), node: node[name] });
}
process.stdout.write(JSON.stringify(out));
"#;

#[test]
fn package_options_fold_constants_as_node_computes_them() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("values-fold");
    let _ = std::fs::remove_dir_all(&dir);
    let files = [
        (
            "node_modules/@nestjs/throttler/package.json",
            r#"{ "name": "@nestjs/throttler", "version": "6.8.0", "main": "index.js", "types": "index.d.ts" }"#,
        ),
        ("node_modules/@nestjs/throttler/index.js", THROTTLER_JS),
        ("node_modules/@nestjs/throttler/index.d.ts", THROTTLER_TYPES),
        (
            "node_modules/@nestjs/schedule/package.json",
            r#"{ "name": "@nestjs/schedule", "version": "12.0.4", "main": "index.js", "types": "index.d.ts" }"#,
        ),
        ("node_modules/@nestjs/schedule/index.js", SCHEDULE_JS),
        ("node_modules/@nestjs/schedule/index.d.ts", SCHEDULE_TYPES),
        ("src/cases.ts", CASES),
    ];
    for (file, text) in files {
        let file = dir.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let values = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../frontend/lib/packages/values.mjs")
        .canonicalize()
        .expect("frontend/lib/packages/values.mjs");
    let script = SCRIPT
        .replace(
            "__VALUES_URL__",
            &format!("{:?}", format!("file://{}", values.display())),
        )
        .replace(
            "__VALUES_PATH__",
            &format!("{:?}", values.display().to_string()),
        )
        .replace("__DIR__", &format!("{:?}", dir.display().to_string()));
    let output = Command::new("node")
        .args(["--input-type=module", "-e", &script])
        .output()
        .expect("node runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let cases: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    let cases = cases.as_array().unwrap();
    let expected_problems: Vec<(&str, &str)> = CASES
        .lines()
        .filter(|line| line.starts_with("export const bad_"))
        .map(|line| {
            let name = line["export const ".len()..].split(' ').next().unwrap();
            (name, line.split_once("; // ").unwrap().1)
        })
        .collect();
    let oks = CASES
        .lines()
        .filter(|line| line.starts_with("export const ok_"))
        .count();
    assert_eq!(cases.len(), oks + expected_problems.len(), "{cases:?}");
    assert!(oks >= 25 && expected_problems.len() >= 12);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        // Without `fold` nothing here is a literal: each stays a Problem, as before.
        assert_eq!(case["plainIsProblem"], true, "{name}: {case}");
        if name.starts_with("ok_") {
            assert_eq!(case["sameAsNode"], true, "{name}: {case}");
            continue;
        }
        let (_, message) = expected_problems.iter().find(|(n, _)| *n == name).unwrap();
        let problem = case["folded"]["problem"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: {case}"));
        assert!(
            problem.contains(message),
            "{name}: {problem:?} lacks {message:?}"
        );
        assert_eq!(
            case["folded"]["inside"], true,
            "{name}: located inside its expression"
        );
    }
    // Spot checks of the values themselves (Node computed the same).
    let value =
        |name: &str| cases.iter().find(|c| c["name"] == name).unwrap()["folded"]["value"].clone();
    assert_eq!(value("ok_mul_const"), serde_json::json!(3_600_000));
    assert_eq!(
        value("ok_add_float"),
        serde_json::json!(0.30000000000000004)
    );
    assert_eq!(value("ok_add_strings"), serde_json::json!("0 22 * * *"));
    assert_eq!(value("ok_enum_package"), serde_json::json!("*/1 * * * *"));
    assert_eq!(value("ok_object_spread_last"), serde_json::json!(3));
    assert_eq!(value("ok_template"), serde_json::json!("0 8-22 1 * *"));
    assert_eq!(
        value("ok_template_parts"),
        serde_json::json!("nightly-3-* * * * * *")
    );
    assert_eq!(value("ok_days"), serde_json::json!(8_640_000.000_000_001));
    assert_eq!(value("ok_weeks"), serde_json::json!(1_814_400_000));
}
