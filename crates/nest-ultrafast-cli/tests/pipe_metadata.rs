//! `metadata.metatype` in a pipe (frontend/lib/design-type.mjs, `classValue()` in
//! handler.mjs): the forms that are refused, the negative controls of
//! difftest/apps/pipe-metadata.
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript and the
//! `@nestjs/*` type declarations).

use std::{path::PathBuf, process::Command};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";
/// Lines 1 to 9 of `app.module.ts`; the pipe's body is line 7.
const APP: &str = "import { ArgumentMetadata, Body, Controller, Injectable, Module, PipeTransform, Post } from '@nestjs/common';
import './other';
export class Dto { age!: number; }
@Injectable()
export class ShowPipe implements PipeTransform {
  transform(value: any, { metatype }: ArgumentMetadata) {
    BODY
  }
}
@Controller()
export class AppController { @Post() show(@Body(ShowPipe) dto: Dto) { return dto; } }
@Module({ controllers: [AppController] })
export class AppModule {}
";

/// The errors of `nest-ultrafast check` for a pipe with `body`, beside `src/other.ts`.
fn errors(name: &str, body: &str, other: &str) -> Vec<String> {
    errors_in(name, &APP.replace("BODY", body), other)
}

/// The same for a whole `src/app.module.ts`.
fn errors_in(name: &str, module: &str, other: &str) -> Vec<String> {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pipe-metadata-{name}"));
    let _ = std::fs::remove_dir_all(&app);
    std::fs::create_dir_all(app.join("src")).unwrap();
    for (path, text) in [
        ("tsconfig.json", TSCONFIG),
        ("src/main.ts", MAIN),
        ("src/app.module.ts", module),
        ("src/other.ts", other),
    ] {
        std::fs::write(app.join(path), text).unwrap();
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

const NOTHING: &str = "export {};\n";
const SAME_NAME: &str = "export class Dto { size!: number; }\n";

#[test]
fn a_metatype_is_compared_with_a_class_whose_name_is_its_own() {
    let body = "return metatype === Dto || metatype === String ? value : metatype?.name;";
    assert_eq!(errors("own", body, NOTHING), Vec::<String>::new());
    assert_eq!(
        errors("same-name", body, SAME_NAME),
        [
            "error[NU0004]: `Dto` is not supported as a value: another class of this application has its name too --> src/app.module.ts:7:25"
        ]
    );
}

#[test]
fn a_metatype_is_not_constructed_or_called() {
    assert_eq!(
        errors(
            "new",
            "return metatype ? new metatype(value) : value;",
            NOTHING
        ),
        [
            "error[NU0004]: `new` is supported for classes of this application only --> src/app.module.ts:7:23"
        ]
    );
}

/// `new ValidationPipe(OPTIONS)` over a body of the type `TYPE`, which is on line 3.
fn validated(name: &str, options: &str, of_type: &str) -> Vec<String> {
    let module = "import { Body, Controller, Get, Headers, Module, Post, Query, ValidationPipe } from '@nestjs/common';
@Controller()
export class AppController { @Post() show(@Body(new ValidationPipe(OPTIONS)) body: TYPE) { return body; }
  @Get() read(@Query('q', new ValidationPipe(OPTIONS)) q: TYPE, @Headers() headers: TYPE) { return [q, headers]; } }
@Module({ controllers: [AppController] })
export class AppModule {}
";
    let module = module.replace("OPTIONS", options).replace("TYPE", of_type);
    errors_in(name, &module, NOTHING)
}

#[test]
fn a_validation_pipe_over_a_global_class_is_refused_where_its_instance_comes_out() {
    // It gives back the value as it came.
    for (name, of_type) in [
        ("map", "Map<string, number>"),
        ("set", "Set<string>"),
        ("error", "Error"),
    ] {
        assert_eq!(validated(name, "", of_type), Vec::<String>::new());
    }
    let refused = |name: &str, column: usize| {
        format!(
            "error[NU0003]: `ValidationPipe` cannot validate `{name}` yet: it makes a `new {name}()` for the value, which is not reproduced --> src/app.module.ts:3:{column}"
        )
    };
    assert_eq!(
        validated(
            "map-transform",
            "{ transform: true }",
            "Map<string, number>"
        ),
        [refused("Map", 96)]
    );
    assert_eq!(
        validated("set-whitelist", "{ whitelist: true }", "Set<string>"),
        [refused("Set", 96)]
    );
    // `new URL()` and `new Symbol()` throw.
    assert_eq!(validated("url", "", "URL"), [refused("URL", 77)]);
    assert_eq!(validated("symbol", "", "symbol"), [refused("Symbol", 77)]);
}
