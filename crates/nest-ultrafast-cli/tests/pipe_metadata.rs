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
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pipe-metadata-{name}"));
    let _ = std::fs::remove_dir_all(&app);
    std::fs::create_dir_all(app.join("src")).unwrap();
    let module = APP.replace("BODY", body);
    for (path, text) in [
        ("tsconfig.json", TSCONFIG),
        ("src/main.ts", MAIN),
        ("src/app.module.ts", &module),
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
