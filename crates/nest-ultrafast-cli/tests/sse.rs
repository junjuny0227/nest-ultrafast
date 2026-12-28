//! Server-sent events (M20, frontend/lib/collect.mjs `readRoute`, handler.mjs
//! `rxSource`/`rxOperator`; runtime `sse.rs`, `js/rx.rs`): `@Sse()` routes returning an
//! Observable of `interval`, `timer`, `of`, `from` or `EMPTY` piped through `map`,
//! `filter`, `take` and `tap` check; every other form is a located diagnostic (the
//! negative controls of difftest/apps/sse and sse-values).
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript and the
//! `@nestjs/*` and `rxjs` declarations).

use std::{path::PathBuf, process::Command};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";
const HEAD: &str = "import { CallHandler, Controller, ExecutionContext, Injectable, MessageEvent, Module, NestInterceptor, Res, Sse, UseInterceptors } from '@nestjs/common';\nimport type { Response } from 'express';\nimport { EMPTY, Observable, asyncScheduler, filter, from, interval, map, of, switchMap, take, tap, timer } from 'rxjs';\n\n@Injectable()\nexport class Passing implements NestInterceptor {\n  intercept(context: ExecutionContext, next: CallHandler): Observable<unknown> {\n    return next.handle();\n  }\n}\n";

/// `nest-ultrafast check` of an app whose controller (with `decorators` above it) has the
/// members `members` (whole lines), with `main` as main.ts: success and stderr. The
/// first member starts at line [`FIRST`].
fn check(name: &str, decorators: &str, members: &[&str], main: &str) -> (bool, String) {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    let mut module = String::from(HEAD);
    module.push_str(&format!(
        "\n{decorators}@Controller()\nexport class EventsController {{\n"
    ));
    for member in members {
        module.push_str(member);
        module.push('\n');
    }
    module.push_str(
        "}\n\n@Module({ controllers: [EventsController], providers: [Passing] })\nexport class AppModule {}\n",
    );
    for (path, text) in [
        ("tsconfig.json", TSCONFIG.to_owned()),
        ("src/main.ts", main.to_owned()),
        ("src/app.module.ts", module),
    ] {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The line of the first member (without controller decorators).
const FIRST: usize = 14;

/// Exactly the diagnostics `expected` (`(file, line, column, code, message)`, each
/// message the whole first line after `error[CODE]: `).
fn refused(
    name: &str,
    decorators: &str,
    members: &[&str],
    main: &str,
    expected: &[(&str, usize, usize, &str, &str)],
) {
    let (ok, stderr) = check(name, decorators, members, main);
    assert!(!ok, "{name} was accepted:\n{stderr}");
    let errors = stderr
        .lines()
        .filter(|line| line.starts_with("error["))
        .count();
    assert_eq!(errors, expected.len(), "{name}:\n{stderr}");
    for (file, line, column, code, message) in expected {
        let head = format!("error[{code}]: {message}");
        let at = format!("--> src/{file}:{line}:{column}");
        let found = stderr.lines().enumerate().any(|(i, text)| {
            text == head
                && stderr
                    .lines()
                    .nth(i + 1)
                    .is_some_and(|next| next.trim() == at)
        });
        assert!(found, "{name}: no `{head}` at {at}:\n{stderr}");
    }
}

/// The handlers of the subset (each two lines: decorator, then the method).
const SUPPORTED: [&str; 11] = [
    "  @Sse('a')\n  a(): Observable<MessageEvent> { return interval(1000).pipe(map((_) => ({ data: { hello: 'world' } }) as MessageEvent)); }",
    "  @Sse()\n  b(): Observable<MessageEvent> { return of({ data: 'x' }, { data: 'y', id: '7', type: 't', retry: 5 }); }",
    "  @Sse('c')\n  c(): Observable<MessageEvent> { return from([1, 2, 3]).pipe(filter((n, i) => n > i), take(2), map((n) => ({ data: `${n}` }))); }",
    "  @Sse('d')\n  d(): Observable<MessageEvent> { return EMPTY; }",
    "  @Sse('e')\n  e(): Observable<MessageEvent> { return timer(50).pipe(tap((n) => console.log(n)), map(() => ({ data: 'late' }))); }",
    "  @Sse('f')\n  async f(): Promise<Observable<MessageEvent>> { await Promise.resolve(); return of({ data: '1' }); }",
    "  @Sse('g')\n  g(): Observable<MessageEvent> { if (Math.random() > 2) { return EMPTY; } return interval().pipe(take(1)).pipe(map((n) => ({ data: `${n}` }))); }",
    "  @Sse('h')\n  h(): Observable<number> { return interval(100).pipe(take(0)); }",
    "  @Sse('i')\n  i(): Observable<MessageEvent> { const n = 3; return of(n, n + 1).pipe(map((x) => ({ data: `${x * n}` }))); }",
    "  @Sse('j')\n  j(): Observable<MessageEvent> { throw new Error('before'); }",
    "  @Sse('k')\n  k(): Observable<MessageEvent> { return from(Promise.resolve({ data: '1' })); }",
];

#[test]
fn the_supported_forms_check() {
    let (ok, stderr) = check("sse-supported", "", &SUPPORTED, MAIN);
    assert!(ok, "{stderr}");
}

const HELP_ROUTES: [&str; 9] = [
    "  @Sse('a', { maxPendingDataLength: 10 })\n  a(): Observable<MessageEvent> { return EMPTY; }",
    "  @Sse('b')\n  b(): Observable<MessageEvent> { return interval(10).pipe(switchMap(() => of({ data: '1' }))); }",
    "  @Sse('c')\n  c(): Observable<MessageEvent> { return interval(10, asyncScheduler).pipe(map(() => ({ data: '1' }))); }",
    "  @Sse('d')\n  d(): Observable<MessageEvent> { return timer(new Date()).pipe(map(() => ({ data: '1' }))); }",
    "  @Sse('e')\n  e(): Observable<MessageEvent> { return from([{ data: '1' }], asyncScheduler); }",
    "  @Sse('f')\n  f(): Observable<MessageEvent> { const list = [{ data: '1' }]; return of(...list); }",
    "  @Sse('g')\n  g(): Observable<MessageEvent> { const events = of({ data: '1' }); return events; }",
    "  @Sse('h')\n  h(@Res() res: Response): Observable<MessageEvent> { return EMPTY; }",
    "  @Sse('i')\n  @UseInterceptors(Passing)\n  i(): Observable<MessageEvent> { return EMPTY; }",
];

#[test]
fn forms_outside_the_subset_are_refused() {
    let line = |route: usize| FIRST + 2 * route;
    refused(
        "sse-refused",
        "",
        &HELP_ROUTES,
        MAIN,
        &[
            (
                "app.module.ts",
                line(0),
                13,
                "NU0001",
                "the options of `@Sse()` are not supported yet",
            ),
            (
                "app.module.ts",
                line(1) + 1,
                60,
                "NU0004",
                "only the RxJS operators `map(callback)`, `filter(callback)`, `take(count)` and `tap(callback)` are supported in an `@Sse()` handler yet",
            ),
            (
                "app.module.ts",
                line(2) + 1,
                55,
                "NU0004",
                "`interval()` takes one number of milliseconds here",
            ),
            (
                "app.module.ts",
                line(3) + 1,
                48,
                "NU0004",
                "`timer()` takes one number of milliseconds here",
            ),
            (
                "app.module.ts",
                line(4) + 1,
                64,
                "NU0004",
                "`from()` takes one value here",
            ),
            (
                "app.module.ts",
                line(5) + 1,
                75,
                "NU0004",
                "a spread argument of `of()` is not supported yet",
            ),
            (
                "app.module.ts",
                line(6) + 1,
                50,
                "NU0004",
                "an Observable is supported here only as the value the `@Sse()` handler returns",
            ),
            (
                "app.module.ts",
                line(7) + 1,
                5,
                "NU0003",
                "`@Res()` on an `@Sse()` route is not supported yet",
            ),
            (
                "app.module.ts",
                line(8),
                3,
                "NU0001",
                "an `@Sse()` route with `@UseInterceptors()` is not supported yet",
            ),
        ],
    );
}

#[test]
fn interceptors_of_the_controller_or_the_application_are_refused_on_sse_routes() {
    let routes = [
        "  @Sse('a')\n  a(): Observable<MessageEvent> { return EMPTY; }",
        "  @Sse('b')\n  b(): Observable<MessageEvent> { return EMPTY; }",
    ];
    let message =
        "an `@Sse()` route of a controller with `@UseInterceptors()` is not supported yet";
    refused(
        "sse-controller-interceptor",
        "@UseInterceptors(Passing)\n",
        &routes,
        MAIN,
        &[
            ("app.module.ts", FIRST + 1, 3, "NU0001", message),
            ("app.module.ts", FIRST + 3, 3, "NU0001", message),
        ],
    );
    let global = MAIN.replace(
        "  await app.listen(3000);",
        "  app.useGlobalInterceptors(new Passing());\n  await app.listen(3000);",
    );
    let global = global.replace(
        "import { AppModule } from './app.module';",
        "import { AppModule, Passing } from './app.module';",
    );
    refused(
        "sse-global-interceptor",
        "",
        &routes[..1],
        &global,
        &[(
            "app.module.ts",
            FIRST,
            3,
            "NU0001",
            "an `@Sse()` route with a global interceptor is not supported yet",
        )],
    );
}

/// The operators an `@Sse()` handler may use stay refused in `intercept()`, whose
/// Observable emits one value.
#[test]
fn filter_and_take_stay_refused_in_an_interceptor() {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sse-interceptor-take");
    let _ = std::fs::remove_dir_all(&app);
    let module = format!(
        "{HEAD}\n@Injectable()\nexport class Taking implements NestInterceptor {{\n  intercept(context: ExecutionContext, next: CallHandler): Observable<unknown> {{\n    return next.handle().pipe(take(1));\n  }}\n}}\n\n@Controller()\n@UseInterceptors(Taking)\nexport class EventsController {{}}\n\n@Module({{ controllers: [EventsController] }})\nexport class AppModule {{}}\n"
    );
    for (path, text) in [
        ("tsconfig.json", TSCONFIG.to_owned()),
        ("src/main.ts", MAIN.to_owned()),
        ("src/app.module.ts", module),
    ] {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr.contains("error[NU0004]: only the RxJS operators `map(callback)` and `tap(callback)` are supported yet\n  --> src/app.module.ts:15:31"),
        "{stderr}"
    );
}
