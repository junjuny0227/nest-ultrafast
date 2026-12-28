//! The builder of `nest build` (frontend/lib/builder.mjs) decides what a pipe sees as
//! `metatype`. What is refused, and how the builder is found; what is supported is compared
//! with the builders themselves in difftest/apps/builder-swc and builder-webpack.
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript and the
//! `@nestjs/*` type declarations).

use std::{path::PathBuf, process::Command};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";
/// The type of the parameter on line 13 is the enum itself for swc.
const APP: &str = "import { ArgumentMetadata, Controller, Get, Injectable, Module, PipeTransform, Query, ValidationPipe } from '@nestjs/common';
import { Status } from './status';
@Injectable()
export class NumberPipe implements PipeTransform {
  transform(value: any, { metatype }: ArgumentMetadata) { return metatype === Number ? Number(value) : value; }
}
@Injectable()
export class TrimPipe implements PipeTransform {
  transform(value: any) { return value?.trim(); }
}
@Controller()
export class AppController {
  @Get() show(@Query('s', PIPE) status: Status) { return { status }; }
}
@Module({ controllers: [AppController] })
export class AppModule {}
";
const STATUS: &str = "export enum Status { Open, Closed }\n";
const REFUSED: &str = "error[NU0003]: with the swc builder the `metatype` of this parameter is `Status` itself, a value that is no class, which is not reproduced for this pipe --> src/app.module.ts:13:47";

/// The errors of `nest-ultrafast check` for the files, in `directory` of a new workspace.
fn errors(name: &str, directory: &str, files: &[(&str, &str)]) -> Vec<String> {
    let workspace = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("builder-{name}"));
    let _ = std::fs::remove_dir_all(&workspace);
    let app = workspace.join(directory);
    let own = [
        ("tsconfig.json", TSCONFIG),
        ("src/main.ts", MAIN),
        ("src/status.ts", STATUS),
    ];
    let own = own.map(|(path, text)| (app.join(path), text));
    let files = files.iter().map(|(path, text)| (app.join(path), *text));
    for (path, text) in own.into_iter().chain(files) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let lines: Vec<&str> = stderr.lines().collect();
    let found: Vec<String> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.starts_with("error["))
        .map(|(i, line)| format!("{line} {}", lines[i + 1].trim()))
        .collect();
    assert_eq!(output.status.success(), found.is_empty(), "{stderr}");
    found
}

const NONE: [&str; 0] = [];

#[test]
fn a_pipe_that_reads_the_metatype_of_an_enum_is_refused_with_swc() {
    let swc = r#"{ "compilerOptions": { "builder": "swc" } }"#;
    let check = |name: &str, pipe: &str| {
        let module = APP.replace("PIPE", pipe);
        errors(
            name,
            ".",
            &[("nest-cli.json", swc), ("src/app.module.ts", &module)],
        )
    };
    assert_eq!(check("reads", "NumberPipe"), [REFUSED]);
    // Neither sees the difference between the enum and `Object`.
    assert_eq!(check("ignores", "TrimPipe"), NONE);
    assert_eq!(
        check("validates", "new ValidationPipe({ transform: true })"),
        NONE
    );
}

#[test]
fn the_builder_is_the_one_nest_build_takes() {
    let module = APP.replace("PIPE", "NumberPipe");
    let module = ("src/app.module.ts", module.as_str());
    let check = |name: &str, nest: &str, more: &[(&str, &str)]| {
        let mut files = vec![module, ("nest-cli.json", nest)];
        files.extend_from_slice(more);
        errors(name, ".", &files)
    };
    let swc = r#"{ "compilerOptions": { "builder": { "type": "swc" } } }"#;
    assert_eq!(check("tsc", "{}", &[]), NONE);
    assert_eq!(check("object", swc, &[]), [REFUSED]);
    // The `build` script's own option wins.
    for (name, nest, script, refused) in [
        ("script", "{}", "nest build -b swc", true),
        (
            "script-long",
            "{}",
            "rimraf dist && nest build api --builder=swc",
            true,
        ),
        ("script-tsc", swc, "nest build --builder tsc", false),
        (
            "script-none",
            swc,
            "nest build && node scripts/x.js -b tsc",
            true,
        ),
    ] {
        let package = format!(r#"{{ "scripts": {{ "build": "{script}" }} }}"#);
        let found = check(name, nest, &[("package.json", &package)]);
        assert_eq!(found.is_empty(), !refused, "{script}");
    }
    // `.swcrc` turns the metadata off: there is no metatype.
    let swcrc =
        "{ // JSON with comments\n \"jsc\": { \"transform\": { \"decoratorMetadata\": false } }, }";
    assert_eq!(check("swcrc", swc, &[(".swcrc", swcrc)]), NONE);
}

#[test]
fn a_project_of_a_workspace_has_a_builder_of_its_own() {
    let module = APP.replace("PIPE", "NumberPipe");
    let check = |name: &str, top: &str, own: &str| {
        let nest = format!(
            r#"{{ "compilerOptions": {{ {top} }}, "projects": {{ "api": {{ "root": "apps/api", "sourceRoot": "apps/api/src", "compilerOptions": {{ "tsConfigPath": "apps/api/tsconfig.json"{own} }} }} }} }}"#
        );
        let files = [
            ("src/app.module.ts", module.as_str()),
            ("../../nest-cli.json", nest.as_str()),
        ];
        errors(name, "apps/api", &files)
    };
    let swc = r#", "builder": "swc""#;
    assert_eq!(check("inherits", r#""builder": "swc""#, ""), [REFUSED]);
    assert_eq!(check("own", r#""builder": "tsc""#, swc), [REFUSED]);
    // A project's builder wins over an inherited `webpack: true`.
    assert_eq!(check("own-webpack", r#""webpack": true"#, swc), [REFUSED]);
    assert_eq!(check("webpack", r#""webpack": true"#, ""), NONE);
}

#[test]
fn without_decorator_metadata_nest_injects_nothing_by_type() {
    let module = "import { Controller, Get, Inject, Injectable, Module } from '@nestjs/common';
@Injectable()
export class Cats { all() { return []; } }
@Controller()
export class AppController {
  constructor(@Inject(Cats) private readonly named: Cats, private readonly cats: Cats) {}
  @Get() show() { return this.named.all(); }
}
@Module({ controllers: [AppController], providers: [Cats] })
export class AppModule {}
";
    let tsconfig = TSCONFIG.replace(
        "\"emitDecoratorMetadata\": true",
        "\"emitDecoratorMetadata\": false",
    );
    assert_ne!(tsconfig, TSCONFIG);
    let files = [
        ("tsconfig.json", tsconfig.as_str()),
        ("src/app.module.ts", module),
    ];
    assert_eq!(
        errors("no-metadata", ".", &files),
        [
            "error[NU0007]: `emitDecoratorMetadata` is off, so Nest does not see the type of `cats` and does not inject it: turn it on in tsconfig.json, or name the token (`@Inject(TOKEN)`) --> src/app.module.ts:6:59"
        ]
    );
    // swc writes it whatever the tsconfig says.
    let swc = r#"{ "compilerOptions": { "builder": "swc" } }"#;
    let files = [files[0], files[1], ("nest-cli.json", swc)];
    assert_eq!(errors("no-metadata-swc", ".", &files), NONE);
}
