//! e-invoice-eu's Nest-level forms (M16 b4): the forms around the supported ones are
//! located diagnostics. `difftest/apps/einvoice-nest`, `sample-19-auth-jwt` and
//! `zone-load` compare the supported ones with real Nest.
//!
//! Like `check.rs`, these need Node.js and `npm install` at the repository root.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A copy of the hello-world app under `target/` with `files` in its `src/`.
fn app_with(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let source = repo().join("difftest/apps/hello-world");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    for entry in std::fs::read_dir(source.join("src")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.join("src").join(entry.file_name())).unwrap();
    }
    for file in ["package.json", "tsconfig.json"] {
        std::fs::copy(source.join(file), dir.join(file)).unwrap();
    }
    for (file, text) in files {
        std::fs::write(dir.join("src").join(file), text).unwrap();
    }
    dir
}

/// `check --json`: the diagnostics' `(file, code, line, column, message)`.
fn check(app: &Path) -> Vec<(String, String, u64, u64, String)> {
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--json", "--app", app.to_str().unwrap()])
        .env("NEST_ULTRAFAST_ENGINE", "/no/engine/for/check")
        .env("NEST_ULTRAFAST_RUNTIME", "/no/runtime/for/check")
        .env("CARGO", "/no/cargo/for/check")
        .env_remove("NEST_ULTRAFAST_FRONTEND")
        .output()
        .expect("run nest-ultrafast");
    let document: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout)).expect("stdout is JSON");
    document["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["file"].as_str().unwrap().to_owned(),
                d["code"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["message"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

const CONTROLLER: &str = "import { Controller, Get, Req } from '@nestjs/common';\n\
import type { Request } from 'express';\n\
\n\
@Controller()\n\
export class AppController {\n\
  @Get()\n\
  root(@Req() req: Request): string {\n\
    const { method, originalUrl: url } = req;\n\
    return this.describe(req, `${method} ${url}`);\n\
  }\n\
\n\
  @Get('rest')\n\
  rest(@Req() req: Request): string {\n\
    const { method, ...others } = req;\n\
    return `${method} ${typeof others}`;\n\
  }\n\
\n\
  @Get('other')\n\
  other(): string {\n\
    return this.describe({} as Request, 'x');\n\
  }\n\
\n\
  private describe(request: Request, text: string): string {\n\
    return `${text} ${request.headers.host === undefined}`;\n\
  }\n\
}\n";

#[test]
fn the_request_is_destructured_and_passed_on_but_nothing_else_stands_for_it() {
    let app = app_with("einv-request", &[("app.controller.ts", CONTROLLER)]);
    let found = check(&app);
    let file = "src/app.controller.ts".to_owned();
    assert_eq!(
        found,
        [
            (
                file.clone(),
                "NU0004".to_owned(),
                14,
                17,
                "a `...rest` element in a pattern of the request is not supported: it would copy the properties Express sets".to_owned()
            ),
            (
                file,
                "NU0004".to_owned(),
                20,
                22,
                "`request` of `describe()` is typed with Express's `Request`: only the request (`context.switchToHttp().getRequest()`, `@Req()`) can be passed to it here".to_owned()
            ),
        ],
        "{found:#?}"
    );
}

const MAIN_BRANCHES: &str = "import { NestFactory } from '@nestjs/core';\n\
import { AppModule } from './app.module';\n\
\n\
async function bootstrap() {\n\
  const app = await NestFactory.create(AppModule);\n\
  await app.listen(process.env.PORT ?? 3000);\n\
}\n\
if (process.env.PLAIN) {\n\
  bootstrap();\n\
} else {\n\
  bootstrap().catch(() => process.exit(3));\n\
}\n";

#[test]
fn a_catch_handler_on_one_branch_only_is_refused() {
    let app = app_with("einv-branches", &[("main.ts", MAIN_BRANCHES)]);
    let found = check(&app);
    assert_eq!(
        found,
        [(
            "src/main.ts".to_owned(),
            "NU0006".to_owned(),
            8,
            1,
            "calls of the bootstrap function with different `.catch()` handlers (or one without) are not supported yet: nest-ultrafast runs one handler for a failed start, whichever call failed".to_owned()
        )],
        "{found:#?}"
    );
}

const CONFIG_MODULE: &str = "import { Injectable, Module } from '@nestjs/common';\n\
import { ConfigModule, ConfigService } from '@nestjs/config';\n\
import { AppController } from './app.controller';\n\
\n\
@Injectable()\n\
export class OwnConfig extends ConfigService {\n\
  constructor() {\n\
    super();\n\
  }\n\
}\n\
\n\
@Module({\n\
  imports: [ConfigModule.forRoot({ validate: (env) => env })],\n\
  controllers: [AppController],\n\
  providers: [OwnConfig],\n\
})\n\
export class AppModule {}\n";

const PLAIN_CONTROLLER: &str = "import { Controller, Get } from '@nestjs/common';\n\
\n\
@Controller()\n\
export class AppController {\n\
  @Get()\n\
  root(): string {\n\
    return 'ok';\n\
  }\n\
}\n";

#[test]
fn a_config_service_subclass_with_a_constructor_and_a_validate_function_are_refused() {
    let app = app_with(
        "einv-config",
        &[
            ("app.module.ts", CONFIG_MODULE),
            ("app.controller.ts", PLAIN_CONTROLLER),
        ],
    );
    let found = check(&app);
    let file = "src/app.module.ts".to_owned();
    assert_eq!(
        found,
        [
            (
                file.clone(),
                "NU0010".to_owned(),
                13,
                34,
                "`validate` is not supported yet: nest-ultrafast does not run a validation function of the environment".to_owned()
            ),
            (
                file,
                "NU0010".to_owned(),
                7,
                1,
                "a constructor in a class that extends `ConfigService` is not supported yet: Nest injects the configuration into the inherited one".to_owned()
            ),
        ],
        "{found:#?}"
    );
}
