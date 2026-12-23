//! Standalone application contexts (M19, `NestFactory.createApplicationContext()`): each
//! form the build refuses is a located diagnostic with its exact text, and the forms it
//! supports pass `check` (negative controls). `difftest/startup.mjs` (`context*` and
//! `sample-18-context` apps) compares what the supported forms do with real Nest.
//!
//! Like `check.rs`, these need Node.js and `npm install` at the repository root.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The modules the contexts are made of: a class provider, a dynamic module the root
/// module imports through a `const`, and a class no module provides.
const CTX: &str = r#"import { DynamicModule, Injectable, Module } from '@nestjs/common';

@Injectable()
export class CtxService {
  hello(): string {
    return 'hello';
  }
}

@Module({})
export class ExtraModule {
  static register(): DynamicModule {
    return { module: ExtraModule, providers: [{ provide: 'EXTRA', useValue: 1 }], exports: ['EXTRA'] };
  }
}

export const EXTRA = ExtraModule.register();

@Module({ imports: [EXTRA], providers: [CtxService] })
export class CtxModule {}

// No module provides it.
@Injectable()
export class Unprovided {}
"#;

/// A dynamic module no module imports.
const LOOSE: &str = r#"import { DynamicModule, Module } from '@nestjs/common';

@Module({})
export class LooseModule {
  static register(): DynamicModule {
    return { module: LooseModule };
  }
}

export const LOOSE = LooseModule.register();
"#;

/// A copy of the hello-world app under `target/` with `ctx.module.ts`, `main.ts` and
/// `files` in its `src/`; its `@nestjs/*` resolve from the repository's `node_modules`.
fn app_with(name: &str, main: &str, files: &[(&str, &str)]) -> PathBuf {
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
    for (file, text) in [("ctx.module.ts", CTX), ("main.ts", main)]
        .iter()
        .chain(files)
    {
        std::fs::write(dir.join("src").join(file), text).unwrap();
    }
    dir
}

/// A module with a class provider, an alias of it and a `useClass` of it under string tokens.
const CTX_PROVIDERS: &str = r#"import { Injectable, Module } from '@nestjs/common';

@Injectable()
export class CtxService {
  hello(): string {
    return 'hello';
  }
}

@Module({ providers: [CtxService, { provide: 'ALIAS', useExisting: CtxService }, { provide: 'CLASS', useClass: CtxService }] })
export class CtxModule {}
"#;

/// [`app_with`] with `ctx.module.ts` replaced by `module`.
fn app_with_module(name: &str, module: &str, main: &str) -> PathBuf {
    let dir = app_with(name, main, &[]);
    std::fs::write(dir.join("src/ctx.module.ts"), module).unwrap();
    dir
}

/// `check --json`: the exit code and the document.
fn check(app: &Path) -> (Option<i32>, serde_json::Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--json", "--app", app.to_str().unwrap()])
        .env("NEST_ULTRAFAST_ENGINE", "/no/engine/for/check")
        .env("NEST_ULTRAFAST_RUNTIME", "/no/runtime/for/check")
        .env("CARGO", "/no/cargo/for/check")
        .env_remove("NEST_ULTRAFAST_FRONTEND")
        .output()
        .expect("run nest-ultrafast");
    let stdout = String::from_utf8_lossy(&output.stdout);
    (
        output.status.code(),
        serde_json::from_str(&stdout).expect("stdout is JSON"),
    )
}

/// The diagnostics' `(code, line, column, message)`, all of `src/main.ts`, by location.
fn located(document: &serde_json::Value) -> Vec<(String, u64, u64, String)> {
    let mut found: Vec<_> = document["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            assert_eq!(d["file"], "src/main.ts", "{d}");
            (
                d["code"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["message"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    found.sort_by_key(|(_, line, column, _)| (*line, *column));
    found
}

fn expected(items: &[(&str, u64, u64, &str)]) -> Vec<(String, u64, u64, String)> {
    items
        .iter()
        .map(|(code, line, column, message)| {
            ((*code).to_owned(), *line, *column, (*message).to_owned())
        })
        .collect()
}

/// The options of `NestFactory.create()` that serve requests, given to a context through a cast (TypeScript refuses them written as they are).
#[test]
fn an_http_option_on_a_context_is_refused() {
    let app = app_with(
        "context-options",
        r#"import { NestApplicationContextOptions } from '@nestjs/common/interfaces/nest-application-context-options.interface';
import { NestFactory } from '@nestjs/core';
import { CtxModule } from './ctx.module';

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(CtxModule, { cors: true, logger: ['error'] } as NestApplicationContextOptions);
  await app.close();
}
bootstrap();
"#,
        &[],
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    assert_eq!(
        located(&document),
        expected(&[(
            "NU0006",
            6,
            71,
            r#"`cors` is an option of the HTTP application `NestFactory.create()` makes: a standalone application context (`NestFactory.createApplicationContext()`) serves no requests"#
        )]),
        "{document}"
    );
}

/// `instrument` (@nestjs/observe) on a context.
#[test]
fn the_instrument_option_on_a_context_is_refused() {
    let app = app_with(
        "context-instrument",
        r#"import { NestFactory } from '@nestjs/core';
import { CtxModule } from './ctx.module';

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(CtxModule, { instrument: { instanceDecorator: (x: unknown) => x } });
  await app.close();
}
bootstrap();
"#,
        &[],
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    assert_eq!(
        located(&document),
        expected(&[(
            "NU0006",
            5,
            71,
            r#"the `instrument` option of `NestFactory.createApplicationContext()` is not supported yet: nest-ultrafast reproduces @nestjs/observe's instrument for an HTTP application's requests"#
        )]),
        "{document}"
    );
}

/// One application per binary.
#[test]
fn a_second_context_is_refused() {
    let app = app_with(
        "context-second",
        r#"import { NestFactory } from '@nestjs/core';
import { CtxModule } from './ctx.module';

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(CtxModule);
  const other = await NestFactory.createApplicationContext(CtxModule);
  await app.close();
  await other.close();
}
bootstrap();
"#,
        &[],
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    assert_eq!(
        located(&document),
        expected(&[(
            "NU0006",
            6,
            23,
            r#"a second `NestFactory.createApplicationContext()` is not supported: the binary runs one application, whose modules it reads from the root module when it is built"#
        )]),
        "{document}"
    );
}

/// `get()` options other than a written `strict`, a module class, `select()` options, a dynamic module made in the call or that no module imports, `init()` on a selected context, `enableShutdownHooks()`.
#[test]
fn calls_the_context_does_not_reproduce_are_located() {
    let app = app_with(
        "context-calls",
        r#"import { NestFactory } from '@nestjs/core';
import { CtxModule, CtxService } from './ctx.module';
import { LOOSE, LooseModule } from './loose.module';

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(CtxModule);
  app.get(CtxService, { each: true });
  app.get(CtxService, { strict: Boolean(process.env.STRICT) });
  app.get(CtxModule);
  app.select(CtxModule, { abortOnError: false });
  app.select(LooseModule.register());
  app.select(LOOSE);
  await app.select(CtxModule).init();
  app.enableShutdownHooks();
  await app.close();
}
bootstrap();
"#,
        &[("loose.module.ts", LOOSE)],
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    assert_eq!(
        located(&document),
        expected(&[
            (
                "NU0006",
                7,
                25,
                r#"`{ each: true }` of `app.get()` is not supported yet: Nest then returns every instance of the token, as an array"#
            ),
            (
                "NU0006",
                8,
                33,
                r#"`strict` of `app.get()` must be `true` or `false` written here"#
            ),
            (
                "NU0006",
                9,
                11,
                r#"`app.get(CtxModule)` of a module class is not supported: Nest returns the module's own instance, which nest-ultrafast does not make"#
            ),
            (
                "NU0006",
                10,
                25,
                r#"the options of `app.select(module, options)` are not supported yet: `{ abortOnError }` there exists from @nestjs/core 12.3.0 on (before, Nest ignores it) and wraps the selected context in its own `ExceptionsZone`"#
            ),
            (
                "NU0006",
                11,
                14,
                r#"`app.select()` takes a module class or the `const` holding a dynamic module the modules import (`imports: [dynamicModule]`) here: Nest finds a dynamic module by the object the `imports` hold, so one made in the call is never found"#
            ),
            (
                "NU0006",
                12,
                3,
                r#"`app.select(LOOSE)` selects a dynamic module that no module of the application imports: Nest throws its `UnknownModuleException` there, naming the dynamic module's class, which nest-ultrafast does not work out"#
            ),
            (
                "NU0006",
                13,
                9,
                r#"`init()` of a context `app.select()` returned is not supported yet: Nest's selected context is a context of its own (its `init()` runs the hooks again, its `useLogger()` flushes nothing); call it on the context `NestFactory.createApplicationContext()` returned"#
            ),
            (
                "NU0006",
                14,
                3,
                r#"`app.enableShutdownHooks()` on a standalone application context is not supported yet: the binary listens for shutdown signals while an HTTP application serves"#
            ),
        ]),
        "{document}"
    );
}

/// `{ strict: true }` where the build cannot tell the context, and `close()` whose promise is read.
#[test]
fn strict_on_an_unknown_context_and_the_value_of_close_are_located() {
    let app = app_with(
        "context-helpers",
        r#"import { INestApplicationContext } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { CtxModule, CtxService } from './ctx.module';

function show(ctx: INestApplicationContext): void {
  const service = ctx.get(CtxService, { strict: true });
  console.log(service.hello());
}

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(CtxModule);
  show(app);
  const closed = await app.close();
  console.log(closed);
}
bootstrap();
"#,
        &[],
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    assert_eq!(
        located(&document),
        expected(&[
            (
                "NU0006",
                6,
                39,
                r#"`app.get(token, { strict: true })` is supported where the build can tell which context it is called on: the one `NestFactory.createApplicationContext()` returned, or `app.select(Module)`, directly or through a `const`"#
            ),
            (
                "NU0006",
                13,
                24,
                r#"`app.close()` is supported as `await app.close();` or `return app.close();` here: the binary runs the shutdown hooks when it is called, Node a few microtasks later, which code running in between would see"#
            ),
        ]),
        "{document}"
    );
}

/// Module metadata as the root (@nestjs/core 12.5.1).
#[test]
fn module_metadata_as_the_root_is_refused() {
    let app = app_with(
        "context-metadata-root",
        r#"import { NestFactory } from '@nestjs/core';
import { CtxService } from './ctx.module';

async function bootstrap() {
  const app = await NestFactory.createApplicationContext({ providers: [CtxService] } as never);
  await app.close();
}
bootstrap();
"#,
        &[],
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    assert_eq!(
        located(&document),
        expected(&[(
            "NU0006",
            5,
            58,
            r#"module metadata as the root (`createApplicationContext({ imports: [...] })`, from @nestjs/core 12.5.1) is not supported yet: the root module must be a class of the application"#
        )]),
        "{document}"
    );
}

/// `init()`/`close()` through a value typed `INestApplicationContext` that is the HTTP application.
#[test]
fn context_methods_on_the_http_application_are_refused() {
    let app = app_with(
        "context-http-app",
        r#"import { INestApplicationContext } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function seed(ctx: INestApplicationContext): Promise<void> {
  await ctx.init();
  await ctx.close();
}

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  await seed(app);
  await app.listen(process.env.PORT ?? 3000);
}
bootstrap();
"#,
        &[],
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    assert_eq!(
        located(&document),
        expected(&[
            (
                "NU0006",
                6,
                9,
                r#"`init()` on Nest's HTTP application is not supported yet: nest-ultrafast reproduces it for a standalone application context (`NestFactory.createApplicationContext()`)"#
            ),
            (
                "NU0006",
                7,
                9,
                r#"`close()` on Nest's HTTP application is not supported yet: nest-ultrafast reproduces it for a standalone application context (`NestFactory.createApplicationContext()`)"#
            ),
        ]),
        "{document}"
    );
}

/// Negative control: the supported forms (options, `useLogger()`, `get()` by class and
/// string token in a helper and directly, `select()` of the dynamic module's `const` and
/// of a module class with `{ strict: true }`, `init()` again, `flushLogs()`, `close()`)
/// pass, and so does `get()` of a class no module provides, which Nest throws at run time.
#[test]
fn the_supported_context_forms_pass() {
    let app = app_with(
        "context-accepted",
        r#"import { INestApplicationContext } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { CtxModule, CtxService, EXTRA, Unprovided } from './ctx.module';

function hello(ctx: INestApplicationContext): string {
  const service = ctx.get(CtxService);
  return service.hello();
}

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(CtxModule, { logger: ['error', 'warn'], bufferLogs: true, abortOnError: false });
  app.useLogger(['log', 'error']);
  console.log(hello(app), app.get('EXTRA'), app.select(EXTRA).get('EXTRA', { strict: true }));
  const strict = app.select(CtxModule).get(CtxService, { strict: true });
  console.log(strict.hello());
  const again = await app.init();
  const service = again.get(CtxService);
  console.log(service.hello());
  if (process.env.MISSING) app.get(Unprovided);
  app.flushLogs();
  await app.close();
}
bootstrap();
"#,
        &[],
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(0), "{document}");
    assert_eq!(document["status"], "supported", "{document}");
    assert_eq!(document["routes"], 0, "{document}");
}

/// Negative control: the same `get()` of a class no module provides stays a build error
/// for the HTTP application, whose `get()` the build resolves.
#[test]
fn an_unprovided_class_stays_refused_on_the_http_application() {
    let app = app_with(
        "context-http-unprovided",
        r#"import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';
import { Unprovided } from './ctx.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  app.get(Unprovided);
  await app.listen(process.env.PORT ?? 3000);
}
bootstrap();
"#,
        &[],
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    assert_eq!(
        located(&document),
        expected(&[(
            "NU0009",
            7,
            3,
            r#"Nest could not find Unprovided element (this provider does not exist in the current context)"#
        )]),
        "{document}"
    );
}

/// Options of `get()` held in a variable, and `useLogger()`/`flushLogs()` on a selected context.
#[test]
fn options_in_a_variable_and_logger_calls_on_a_selected_context_are_located() {
    let app = app_with_module(
        "context-more",
        CTX_PROVIDERS,
        r#"import { GetOrResolveOptions } from '@nestjs/common/interfaces/nest-application-context.interface';
import { NestFactory } from '@nestjs/core';
import { CtxModule, CtxService } from './ctx.module';

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(CtxModule, { logger: false });
  const options: GetOrResolveOptions = { strict: true };
  app.get(CtxService, options);
  app.select(CtxModule).useLogger(false);
  app.select(CtxModule).flushLogs();
  console.log(app.get('CLASS'));
  await app.close();
}
bootstrap();
"#,
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    assert_eq!(
        located(&document),
        expected(&[
            (
                "NU0006",
                8,
                23,
                r#"`app.get()`'s options must be written here: `{ strict: true }` or `{ strict: false }`"#
            ),
            (
                "NU0006",
                9,
                3,
                r#"`useLogger()` of a context `app.select()` returned is not supported yet: Nest's selected context is a context of its own (its `init()` runs the hooks again, its `useLogger()` flushes nothing); call it on the context `NestFactory.createApplicationContext()` returned"#
            ),
            (
                "NU0006",
                10,
                3,
                r#"`flushLogs()` of a context `app.select()` returned is not supported yet: Nest's selected context is a context of its own (its `init()` runs the hooks again, its `useLogger()` flushes nothing); call it on the context `NestFactory.createApplicationContext()` returned"#
            ),
        ]),
        "{document}"
    );
}

/// A string token whose provider is a class (`useClass`) or an alias (`useExisting`): the bootstrap reads a string token as a value.
#[test]
fn a_string_token_of_a_class_or_an_alias_is_refused() {
    let app = app_with_module(
        "context-string-class",
        CTX_PROVIDERS,
        r#"import { NestFactory } from '@nestjs/core';
import { CtxModule } from './ctx.module';

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(CtxModule, { logger: false });
  console.log(app.get('CLASS'));
  const alias = app.get('ALIAS');
  console.log(alias === app.get('CLASS'), typeof alias);
  await app.close();
}
bootstrap();
"#,
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    assert_eq!(
        located(&document),
        expected(&[
            (
                "NU0006",
                6,
                15,
                r#"`app.get('CLASS')` returns an instance of a class, an alias or a controller here, which is not supported yet for a string token: the bootstrap code reads a string token's provider as a value (`useValue`, `useFactory`)"#
            ),
            (
                "NU0006",
                7,
                17,
                r#"`app.get('ALIAS')` returns an instance of a class, an alias or a controller here, which is not supported yet for a string token: the bootstrap code reads a string token's provider as a value (`useValue`, `useFactory`)"#
            ),
            (
                "NU0006",
                8,
                25,
                r#"`app.get('CLASS')` returns an instance of a class, an alias or a controller here, which is not supported yet for a string token: the bootstrap code reads a string token's provider as a value (`useValue`, `useFactory`)"#
            ),
        ]),
        "{document}"
    );
}

/// A package's module as the root.
#[test]
fn a_package_module_as_the_root_is_refused() {
    let app = app_with_module(
        "context-package-root",
        CTX_PROVIDERS,
        r#"import { ConfigModule } from '@nestjs/config';
import { NestFactory } from '@nestjs/core';

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(ConfigModule);
  await app.close();
}
bootstrap();
"#,
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    assert_eq!(
        located(&document),
        expected(&[(
            "NU0006",
            5,
            58,
            r#"the root module must be a class declared in this application, known when the application is built"#
        ),]),
        "{document}"
    );
}

/// `forceConsole`.
#[test]
fn force_console_on_a_context_is_refused() {
    let app = app_with_module(
        "context-force-console",
        CTX_PROVIDERS,
        r#"import { NestFactory } from '@nestjs/core';
import { CtxModule } from './ctx.module';

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(CtxModule, { logger: false, forceConsole: true });
  await app.close();
}
bootstrap();
"#,
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    assert_eq!(
        located(&document),
        expected(&[(
            "NU0006",
            5,
            86,
            r#"the `forceConsole` option of `NestFactory.createApplicationContext()` is not supported yet: the binary writes Nest's logger lines in its own form"#
        ),]),
        "{document}"
    );
}
