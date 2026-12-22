//! The arguments of @nestjs/swagger's decorators that only read values existing when the
//! class is defined (frontend/lib/packages/values.mjs `loadTimeProblem`): the forms real
//! apps use are accepted, and their neighbours that the build cannot prove stay located
//! NU0010s.
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript and the
//! `@nestjs/*` type declarations the fixture imports).

use std::{path::PathBuf, process::Command};

fn nest_ultrafast(args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(args)
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

const COULD_BE_NULLISH: &str = "could be `null` or `undefined` when this decorator runs: nest-ultrafast reads properties of enums, classes, namespace imports and object literal `const`s here";
const NOT_SCALAR: &str = "is not a string, number or boolean: `+` takes only those here (it converts other values by calling their methods, or throws)";
const NOT_ARRAY: &str = "iterates a value that is not known to be an array when this decorator runs: nest-ultrafast spreads array literal `const`s here";

#[test]
fn swagger_arguments_accept_what_node_only_reads_and_locate_the_rest() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/swagger-values");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let expected = [
        // `'Options: ' + OPTIONS`: an object converted by `+`.
        ("src/rejected.dto.ts:20:45", format!("`OPTIONS` {NOT_SCALAR}")),
        // `[...ROLE_SET]`, `[...NAME]`: a Set and a string are iterated by their own iterators.
        ("src/rejected.dto.ts:23:25", format!("`...ROLE_SET` {NOT_ARRAY}")),
        ("src/rejected.dto.ts:26:25", format!("`...NAME` {NOT_ARRAY}")),
        // `'Big: ' + BIG`: a bigint (`1n + 1` throws).
        ("src/rejected.dto.ts:29:41", format!("`BIG` {NOT_SCALAR}")),
        // Of a regular expression, only `source` and `flags`.
        (
            "src/rejected.dto.ts:32:27",
            "`REGEX.UK_POSTCODE.global`: nest-ultrafast reads only `source` and `flags` of a regular expression here".to_string(),
        ),
        // Past the end, after a spread, at a hole: Node would read `undefined`.
        ("src/rejected.dto.ts:35:27", format!("`EXAMPLES.DOM.RATES[1]` {COULD_BE_NULLISH}")),
        ("src/rejected.dto.ts:38:27", format!("`AFTER_SPREAD[1]` {COULD_BE_NULLISH}")),
        ("src/rejected.dto.ts:41:27", format!("`HOLES[0]!` {COULD_BE_NULLISH}")),
        // A spread of a call's result, a shorthand of a `let`.
        ("src/rejected.dto.ts:44:27", format!("`DYNAMIC.k` {COULD_BE_NULLISH}")),
        ("src/rejected.dto.ts:47:27", format!("`HOLDER.current` {COULD_BE_NULLISH}")),
    ];
    for (location, message) in &expected {
        assert!(
            stderr.contains(&format!(
                "error[NU0010]: `@ApiProperty()`: {message}\n  --> {location}\n"
            )),
            "missing {message} at {location} in:\n{stderr}"
        );
    }
    // Shorthands (`{ INDUSTRY }`), spreads of object literals (`{ ...CORE, ...EXTRA }`),
    // `RATES[0]`, an enum through a namespace import (`ENUMS.COLOR.Red`), `source`/`flags`
    // of a regular expression and the expression itself, `+` of strings and numbers, and
    // spreads of array literal `const`s in arrays and decorator arguments are accepted.
    for file in [
        "src/values.dto.ts",
        "src/values.controller.ts",
        "src/constants.ts",
    ] {
        assert!(
            !stderr.contains(&format!("--> {file}")),
            "{file} in:\n{stderr}"
        );
    }
    // `dynamicBase()` runs when the file loads, and nothing translated reads `DYNAMIC`.
    assert!(
        stderr.contains(
            "error[NU0004]: `DYNAMIC` is not supported yet: Node computes it when its file loads, which calls `dynamicBase()` of the application, and the binary computes only the module-level values that translated code reads, which `DYNAMIC` is not\n  --> src/rejected.dto.ts:14:22\n"
        ),
        "{stderr}"
    );
    assert!(stderr.contains("(11 errors)"), "{stderr}");
}
