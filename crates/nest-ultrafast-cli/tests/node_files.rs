//! Node's files and module paths at run time (M20, frontend/lib/handler.mjs
//! `readFileSyncArguments`/`modulePath`, runtime `js/node.rs` `read_file_sync`/
//! `module_path`): `fs.readFileSync()`, `__dirname`/`__filename`,
//! `fileURLToPath(import.meta.url)`, and the `node:path` functions as @types/node 25+
//! declares them. The forms nest-ultrafast does not reproduce are located diagnostics
//! (the negative controls of difftest/apps/stdlib-node `files.controller.ts`).
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript and the
//! `@nestjs/*` and `@types/node` declarations).

use std::{
    path::{Path, PathBuf},
    process::Command,
};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";
const HEAD: &str = "import { Controller, Get, Module } from '@nestjs/common';\nimport { readFile, readFileSync } from 'fs';\nimport { promisify } from 'util';\nimport * as path from 'path';\nimport { join, win32 } from 'path';\nimport { fileURLToPath } from 'url';\n\n@Controller()\nexport class FilesController {";

/// `nest-ultrafast check` of an app whose module has one route per body (`r0`, `r1`, ...),
/// after `prepare` ran on its directory: success and stderr.
fn check(name: &str, routes: &[&str], prepare: impl Fn(&Path)) -> (bool, String) {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    let mut module = String::from(HEAD);
    for (i, body) in routes.iter().enumerate() {
        module.push_str(&format!(
            "\n  @Get('r{i}')\n  r{i}() {{\n    {body}\n  }}\n"
        ));
    }
    module
        .push_str("}\n\n@Module({ controllers: [FilesController] })\nexport class AppModule {}\n");
    for (path, text) in [
        ("tsconfig.json", TSCONFIG.to_owned()),
        ("src/main.ts", MAIN.to_owned()),
        ("src/app.module.ts", module),
    ] {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    prepare(&app);
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The line of route `index`'s body.
fn line_of(index: usize) -> usize {
    12 + 5 * index
}

/// Exactly the diagnostics `expected` (`(route, code, message, column)`, each message
/// the whole first line after `error[CODE]: `).
fn refused(
    name: &str,
    routes: &[&str],
    prepare: impl Fn(&Path),
    expected: &[(usize, &str, &str, usize)],
) {
    let (ok, stderr) = check(name, routes, prepare);
    assert!(!ok, "{name} was accepted:\n{stderr}");
    let errors = stderr
        .lines()
        .filter(|line| line.starts_with("error["))
        .count();
    assert_eq!(errors, expected.len(), "{name}:\n{stderr}");
    for (route, code, message, column) in expected {
        let head = format!("error[{code}]: {message}");
        let at = format!("--> src/app.module.ts:{}:{column}", line_of(*route));
        let found = stderr.lines().enumerate().any(|(i, line)| {
            line == head
                && stderr
                    .lines()
                    .nth(i + 1)
                    .is_some_and(|next| next.trim() == at)
        });
        assert!(found, "{name}: no `{head}` at {at}:\n{stderr}");
    }
}

/// @types/node 26.6.12's `path.d.ts` (`namespace path`, `path as win32`) over a copy of
/// the root's @types/node in the app's `node_modules`, which `"types": ["node"]` resolves
/// first. The file in `fixtures/types-node-26` is 26.6.12's as published (MIT).
fn types_node_26(app: &Path) {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let types = app.join("node_modules/@types/node");
    copy_dir(&manifest.join("../../node_modules/@types/node"), &types);
    std::fs::copy(
        manifest.join("tests/fixtures/types-node-26/path.d.ts"),
        types.join("path.d.ts"),
    )
    .unwrap();
    let path = std::fs::read_to_string(types.join("path.d.ts")).unwrap();
    assert!(path.contains("namespace path {") && !path.contains("interface PlatformPath"));
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// Routes with the forms nest-ultrafast reproduces.
const SUPPORTED: [&str; 6] = [
    "return readFileSync(join(__dirname, 'a.txt')).toString();",
    "return readFileSync('a.txt', 'utf8') + readFileSync('a.txt', { encoding: 'base64' });",
    "return path.dirname(__filename) + path.resolve(__dirname, '..');",
    "const name: string = 'a.txt'; return readFileSync(path.join('files', name), 'latin1').length;",
    "return path.posix.join('a', 'b');",
    "return path.sep + path.delimiter;",
];

#[test]
fn the_supported_forms_check() {
    let (ok, stderr) = check("files-supported", &SUPPORTED, |_| {});
    assert!(ok, "{stderr}");
}

#[test]
fn the_supported_forms_check_where_types_node_26_declares_path_as_a_namespace() {
    let (ok, stderr) = check("files-types26-supported", &SUPPORTED, types_node_26);
    assert!(ok, "{stderr}");
}

const READ_HELP_ROUTES: [&str; 4] = [
    "return readFileSync(3 as number).toString();",
    "return readFileSync('a.txt', { flag: 'r' }).toString();",
    "const enc = 'utf8'; return readFileSync('a.txt', enc);",
    "return fileURLToPath('file:///tmp/a');",
];

#[test]
fn read_forms_outside_the_subset_are_refused() {
    refused(
        "files-refused",
        &READ_HELP_ROUTES,
        |_| {},
        &[
            (
                0,
                "NU0004",
                "`readFileSync()` of a path that is not typed `string` (a file descriptor, a Buffer or a URL) is not supported yet",
                25,
            ),
            (
                1,
                "NU0004",
                "`readFileSync()` takes `{ encoding }` only here",
                36,
            ),
            (
                2,
                "NU0004",
                "`readFileSync()` takes an encoding written as a string literal here",
                54,
            ),
            (
                3,
                "NU0004",
                "`fileURLToPath()` is supported of `import.meta.url` only yet",
                12,
            ),
        ],
    );
}

#[test]
fn win32_through_the_alias_of_types_node_26_is_refused() {
    refused(
        "files-types26-win32",
        &[
            "return win32.join('a', 'b');",
            "return path.win32.basename('a');",
        ],
        types_node_26,
        &[
            (
                0,
                "NU0004",
                "`path.win32.join()` is not supported: only the POSIX functions of `node:path` are",
                18,
            ),
            (
                1,
                "NU0004",
                "`path.win32.basename()` is not supported: only the POSIX functions of `node:path` are",
                23,
            ),
        ],
    );
}

/// A function `promisify()` made from one of `fs` (its type is @types/node's
/// `readFile.__promisify__`) is no function of `fs`: refused as any other call.
#[test]
fn a_promisified_fs_function_is_no_fs_function() {
    refused(
        "files-promisify",
        &["return readAsync('a.txt');"],
        |app| {
            let module = app.join("src/app.module.ts");
            let text = std::fs::read_to_string(&module).unwrap();
            let text = text.replace(
                "\n@Controller()",
                "const readAsync = promisify(readFile);\n@Controller()",
            );
            std::fs::write(module, text).unwrap();
        },
        &[(0, "NU0004", "this call is not supported yet", 12)],
    );
}

#[test]
fn dirname_in_an_es_module_is_refused() {
    refused(
        "files-esm-dirname",
        &[
            "return __dirname;",
            "return import.meta.dirname + fileURLToPath(import.meta.url);",
        ],
        |app| {
            std::fs::write(app.join("package.json"), "{ \"type\": \"module\" }\n").unwrap();
            std::fs::write(
                app.join("src/main.ts"),
                MAIN.replace("./app.module'", "./app.module.js'"),
            )
            .unwrap();
        },
        &[(
            0,
            "NU0004",
            "`__dirname` is not defined in an ES module: Node throws a ReferenceError (`dirname(fileURLToPath(import.meta.url))` is the module's directory)",
            12,
        )],
    );
}
