//! Forms of the entry file that mean the same on both adapters (M23): `const app = await
//! NestFactory.create(...)` at the top level, a provider's method called on `app.get(X)`
//! itself, and the messages of a bootstrap the build does not read. The behaviour is
//! difftest/apps/bootstrap-top-level and fastify-top-level.
//!
//! These need Node.js and `npm install` at the repository root.

use std::{path::PathBuf, process::Command};

const TSCONFIG: &str = r#"{ "compilerOptions": { "module": "nodenext", "target": "es2023", "strict": true, "experimentalDecorators": true, "emitDecoratorMetadata": true, "strictPropertyInitialization": false, "outDir": "dist", "rootDir": "src", "types": ["node"], "skipLibCheck": true }, "include": ["src"] }"#;
const MODULE: &str = "import { Controller, Get, Injectable, Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
@Injectable() export class Svc { name = 'n'; get upper() { return this.name.toUpperCase(); } port() { return 4000; } async later() { return 4000; } }
@Controller() export class C { @Get() a() { return 'x'; } }
@Module({ imports: [ConfigModule.forRoot()], controllers: [C], providers: [Svc] })
export class AppModule {}
";
const EXPRESS: &str = "NestFactory.create<NestExpressApplication>(AppModule)";
const FASTIFY: &str = "NestFactory.create<NestFastifyApplication>(AppModule, new FastifyAdapter())";
const NOT_READ: &str = "NU0006 this `NestFactory.create()` is not in the bootstrap nest-ultrafast reads: the entry file's top-level statements and the functions of the application they call";
const NEVER: &str = "NU0006 the bootstrap code never calls `NestFactory.create()`";
const CHOSEN: &str = "NU0006 the HTTP adapter of `NestFactory.create()` must be `new ExpressAdapter()` or `new FastifyAdapter()` written as the argument here, not chosen when the application starts: the binary is built for one adapter";
const OTHER_ADAPTER: &str = "NU0006 an HTTP adapter other than `new ExpressAdapter()` or `new FastifyAdapter()` written here (`NestFactory.create(AppModule, adapter, options)`) is not supported";
const LISTEN_OPTIONS: &str = "NU0006 an options object of `app.listen()` is not supported on Fastify yet: it takes a port and a host here";

/// `src/main.ts`: seven lines of imports, then `code` from line 8 on.
fn main_ts(code: &str) -> String {
    format!(
        "import {{ NestFactory }} from '@nestjs/core';\nimport {{ Logger }} from '@nestjs/common';\nimport {{ ConfigService }} from '@nestjs/config';\nimport {{ type NestExpressApplication }} from '@nestjs/platform-express';\nimport {{ FastifyAdapter, type NestFastifyApplication }} from '@nestjs/platform-fastify';\nimport {{ AppModule, Svc }} from './app.module.js';\nexport type Used = [Logger, ConfigService, NestExpressApplication, NestFastifyApplication, FastifyAdapter, Svc];\n{code}\n"
    )
}

/// The diagnostics of `check`, each with its place, in order.
fn check(name: &str, main: &str, module: &str) -> Vec<(String, String)> {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("bootstrap-forms-{name}"));
    let _ = std::fs::remove_dir_all(&app);
    for (path, text) in [
        ("package.json", r#"{ "name": "app", "type": "module" }"#),
        ("tsconfig.json", TSCONFIG),
        ("src/main.ts", main),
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
    let lines: Vec<&str> = stderr.lines().collect();
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if let Some(rest) = line.strip_prefix("error[") {
            let (code, message) = rest.split_once("]: ").unwrap();
            let at = lines[i + 1].trim().trim_start_matches("--> ");
            found.push((format!("{code} {message}"), at.to_owned()));
        }
    }
    assert_eq!(
        output.status.success(),
        found.is_empty(),
        "{name}: {stderr}"
    );
    found
}

/// Exactly these diagnostics, in this order.
fn expect(name: &str, code: &str, expected: &[(&str, &str)]) {
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(message, at)| ((*message).to_owned(), (*at).to_owned()))
        .collect();
    assert_eq!(check(name, &main_ts(code), MODULE), expected, "{name}");
}

#[test]
fn a_method_of_what_app_get_returns_is_called_in_place() {
    for (adapter, create) in [("express", EXPRESS), ("fastify", FASTIFY)] {
        for (i, body) in [
            "await app.listen(app.get(ConfigService).get('PORT')!);",
            "await app.listen(app.get(ConfigService).getOrThrow('PORT'));",
            "await app.listen(app.get(ConfigService).get<number>('PORT', 3000), '0.0.0.0');",
            "await app.listen(Number(app.get(ConfigService).get('PORT')) || 3000);",
            "await app.listen((app.get<ConfigService>(ConfigService)).get('PORT')!);",
            "const port = app.get(ConfigService).get('PORT');\n  await app.listen(port);",
            "await app.listen(app.get(Svc).port());",
            "await app.listen(await app.get(Svc).later());",
            "await app.listen((await app.resolve(Svc)).port());",
            "await app.listen(3000);\n  console.log(app.get(ConfigService).get('X'), await app.getUrl());",
        ]
        .into_iter()
        .enumerate()
        {
            let code = format!(
                "async function bootstrap() {{\n  const app = await {create};\n  {body}\n}}\nvoid bootstrap();"
            );
            expect(&format!("get-{adapter}-{i}"), &code, &[]);
        }
        for (name, body, message, at) in [
            (
                "set",
                "app.get(ConfigService).set('PORT', 1);",
                "NU0010 `set()` of `ConfigService` (@nestjs/config) is not supported yet",
                "src/main.ts:10:26",
            ),
            (
                "unawaited",
                "app.get(Svc).later();",
                "NU0004 `later` is async: its promise must be awaited or returned here",
                "src/main.ts:10:3",
            ),
        ] {
            let code = format!(
                "async function bootstrap() {{\n  const app = await {create};\n  {body}\n  await app.listen(3000);\n}}\nvoid bootstrap();"
            );
            expect(&format!("{name}-{adapter}"), &code, &[(message, at)]);
        }
    }
}

/// What `app.get(X)` returns is an instance the container made: its methods are called
/// and it is compared, anything that would read its fields is refused where it is.
#[test]
fn an_instance_of_the_container_is_used_for_its_methods() {
    fn code(create: &str, body: &str) -> String {
        format!(
            "async function bootstrap() {{\n  const app = await {create};\n  {body}\n  await app.listen(3000);\n}}\nvoid bootstrap();"
        )
    }
    let only = |shown: &str| {
        format!(
            "of an instance the container made, only methods can be called (`{shown}.method()`)"
        )
    };
    let read = |name: &str, shown: &str| {
        format!(
            "NU0006 `{name}` of what `{shown}` returns is not supported yet: {}",
            only(shown)
        )
    };
    let apart = |shown: &str| {
        format!(
            "NU0006 taking apart what `{shown}` returns is not supported yet: {}",
            only(shown)
        )
    };
    let given = |shown: &str| {
        format!(
            "NU0006 what `{shown}` returns is not supported here: {}, also through a `const`; the call itself can also be the logger of `app.useLogger()`, a condition or compared with `===`",
            only(shown)
        )
    };
    let application = |what: &str, method: &str| {
        format!(
            "NU0006 {what} of the application is supported only as a method called there (`app.{method}()`)"
        )
    };
    let get = "app.get(Svc)";
    let resolve = "(await app.resolve(Svc))";
    for (adapter, create) in [("express", EXPRESS), ("fastify", FASTIFY)] {
        for (i, body) in [
            "console.log(app.get(Svc) === app.get(Svc), app.get(Svc) !== (await app.resolve(Svc)));",
            "console.log(typeof app.get(Svc), !app.get(Svc), app.get(Svc) ? 1 : 2);",
            "if (app.get(Svc)) console.log(1);\n  app.get(Svc);",
            "const svc = app.get(Svc)!;\n  console.log((svc).port());",
            "console.log((app.get(Svc) as Svc)!.port());",
        ]
        .into_iter()
        .enumerate()
        {
            expect(&format!("used-{adapter}-{i}"), &code(create, body), &[]);
        }
        for (i, (body, message, at)) in [
            ("console.log(app.get(Svc).name);", read("name", get), 15),
            ("console.log(app.get(Svc)['name']);", read("name", get), 15),
            ("console.log(app.get(Svc)?.name);", read("name", get), 15),
            ("console.log(app.get(Svc).upper);", read("upper", get), 15),
            (
                "console.log((app.get(Svc) as any).name);",
                read("name", get),
                15,
            ),
            (
                "console.log(typeof app.get(Svc).port);",
                read("port", get),
                22,
            ),
            ("app.get(Svc).name = 'z';", read("name", get), 3),
            (
                "const { name } = app.get(Svc); console.log(name);",
                apart(get),
                9,
            ),
            (
                "console.log((await app.resolve(Svc)).name);",
                read("name", resolve),
                15,
            ),
            (
                "const { name } = await app.resolve(Svc); console.log(name);",
                apart(resolve),
                9,
            ),
            ("console.log(app.get(Svc));", given(get), 15),
            ("console.log({ ...app.get(Svc) }.name);", given(get), 20),
            ("console.log(app.get(Svc) instanceof Svc);", given(get), 15),
            (
                "const all = [app.get(Svc)]; console.log(all[0].name);",
                given(get),
                16,
            ),
            (
                "let svc = app.get(Svc); console.log(svc.name);",
                given(get),
                13,
            ),
            (
                "console.log(typeof app.listen);",
                application("`listen`", "listen"),
                22,
            ),
            (
                "const { listen } = app; console.log(typeof listen);",
                application("a property", "method"),
                9,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let at = format!("src/main.ts:10:{at}");
            expect(
                &format!("instance-{adapter}-{i}"),
                &code(create, body),
                &[(message.as_str(), at.as_str())],
            );
        }
    }
}

/// An object is refused by its type; the type a generic method infers from `listen()`'s
/// own parameter says nothing (`get('PORT')` above).
#[test]
fn an_options_object_of_listen_is_refused_on_fastify() {
    for (name, argument, at) in [
        ("literal", "{ port: 3000 }", "src/main.ts:10:18"),
        ("const", "options", "src/main.ts:10:18"),
        ("call", "make()", "src/main.ts:10:18"),
    ] {
        let code = format!(
            "const options = {{ port: 3000 }}; function make() {{ return options; }}\nconst app = await {FASTIFY};\nawait app.listen({argument});"
        );
        expect(&format!("listen-{name}"), &code, &[(LISTEN_OPTIONS, at)]);
    }
}

#[test]
fn an_application_at_the_top_level_of_the_entry_file() {
    for (adapter, create) in [("express", EXPRESS), ("fastify", FASTIFY)] {
        for (i, code) in [
            "const app = await CREATE;\nawait app.listen(3000);",
            "export const app = await CREATE;\nconst config = app.get(ConfigService);\nconst port = config.get('PORT') ?? 3000;\nconst logger = new Logger('Main');\nawait app.listen(port, '0.0.0.0', () => { console.log(port); });\nfunction url(text: string) { logger.log(text); }\nurl(await app.getUrl());",
            "const port = process.env.PORT ?? 3000;\nconst app = await CREATE;\nfunction setup(a: typeof app) { a.setGlobalPrefix('api'); }\nsetup(app);\nif (process.env.X) console.log('x');\nawait app.listen(port);",
            "async function bootstrap() {\n  const app = await CREATE;\n  await app.listen(3000);\n  return app;\n}\nconst app = await bootstrap();\nconsole.log(await app.getUrl());",
        ]
        .into_iter()
        .enumerate()
        {
            expect(
                &format!("top-{adapter}-{i}"),
                &code.replace("CREATE", create),
                &[],
            );
        }
        let read = |name: &str| {
            format!(
                "NU0004 `{name}` is a `const` the entry file computes with or after a top-level `await`: only the entry file's own statements can read it here, not a function, a class or another file (pass it as an argument)"
            )
        };
        for (name, code, expected) in [
            (
                "function",
                "const app = await CREATE;\nfunction go() { app.setGlobalPrefix('api'); }\ngo();\nawait app.listen(3000);",
                vec![(read("app"), "src/main.ts:9:17")],
            ),
            (
                "computed",
                "const app = await CREATE;\nconst now = Date.now();\nfunction go() { return now; }\nconsole.log(go());\nawait app.listen(3000);",
                vec![(read("now"), "src/main.ts:10:24")],
            ),
            (
                "after",
                "async function bootstrap() {\n  const app = await CREATE;\n  await app.listen(3000);\n}\nawait bootstrap();\nconst x = await Promise.resolve(1);\nconsole.log(x);",
                vec![
                    ("NU0006 a statement after the awaited call of the bootstrap function is not supported yet".to_owned(), "src/main.ts:13:1"),
                    ("NU0006 a statement after the awaited call of the bootstrap function is not supported yet".to_owned(), "src/main.ts:14:1"),
                ],
            ),
        ] {
            let expected: Vec<(&str, &str)> =
                expected.iter().map(|(m, at)| (m.as_str(), *at)).collect();
            expect(
                &format!("top-{name}-{adapter}"),
                &code.replace("CREATE", create),
                &expected,
            );
        }
    }
}

/// `const`s after a top-level `await` run in the entry file only: another file that
/// imports one is refused where it reads it.
#[test]
fn another_file_cannot_read_the_application() {
    let module = MODULE.replace("return 'x';", "return app.get(Svc).port();");
    let module = format!("import {{ app }} from './main.js';\n{module}");
    let main = main_ts(&format!(
        "export const app = await {FASTIFY};\nawait app.listen(3000);"
    ));
    assert_eq!(
        check("top-imported", &main, &module),
        [(
            "NU0004 `app` is a `const` the entry file computes with or after a top-level `await`: only the entry file's own statements can read it here, not a function, a class or another file (pass it as an argument)".to_owned(),
            "src/app.module.ts:5:52".to_owned(),
        )]
    );
}

/// "never calls `NestFactory.create()`" only where no file calls it.
#[test]
fn a_bootstrap_that_is_not_read() {
    expect("never", "console.log('x');", &[(NEVER, "src/main.ts:1:1")]);
    expect(
        "not-called",
        &format!(
            "export async function bootstrap() {{\n  const app = await {EXPRESS};\n  await app.listen(3000);\n}}"
        ),
        &[(NOT_READ, "src/main.ts:9:21")],
    );
    // Refused already in the same statement: one diagnostic says why.
    expect(
        "let",
        &format!("let app = await {EXPRESS};\nawait app.listen(3000);"),
        &[
            (
                "NU0006 a top-level `let` or `var` in the entry file is not supported yet",
                "src/main.ts:8:1",
            ),
            (
                "NU0004 `app` is a module-level `let`: only module-level `const`s are supported yet",
                "src/main.ts:9:7",
            ),
        ],
    );
}

#[test]
fn an_adapter_chosen_at_startup_is_refused() {
    let code = |adapter: &str| {
        format!(
            "import {{ ExpressAdapter }} from '@nestjs/platform-express';\nfunction make() {{ return new FastifyAdapter(); }}\nasync function bootstrap() {{\n  const app = await NestFactory.create(AppModule, {adapter});\n  await app.listen(3000);\n}}\nvoid bootstrap();\nexport type Kept = [ExpressAdapter, typeof make];"
        )
    };
    for (name, adapter, message, at) in [
        (
            "both",
            "process.env.E ? new ExpressAdapter() : new FastifyAdapter()",
            CHOSEN,
            "src/main.ts:11:51",
        ),
        (
            "one",
            "process.env.E ? new FastifyAdapter() : new FastifyAdapter()",
            CHOSEN,
            "src/main.ts:11:51",
        ),
        ("function", "make()", OTHER_ADAPTER, "src/main.ts:11:21"),
        (
            "options",
            "process.env.E ? { cors: true } : { cors: false }",
            "NU0006 the options of `NestFactory.create()` must be an object literal here",
            "src/main.ts:11:51",
        ),
    ] {
        expect(&format!("adapter-{name}"), &code(adapter), &[(message, at)]);
    }
}

/// No path of node_modules in a message.
#[test]
fn a_namespace_import_of_swagger_is_named() {
    expect(
        "swagger",
        &format!(
            "import * as swagger from '@nestjs/swagger';\nconst app = await {EXPRESS};\nconst config = new swagger.DocumentBuilder().setTitle('x').build();\nswagger.SwaggerModule.setup('docs', app, swagger.SwaggerModule.createDocument(app, config));\nawait app.listen(3000);"
        ),
        &[
            (
                "NU0006 `swagger.DocumentBuilder` of a namespace import of @nestjs/swagger is not supported in the bootstrap's code: import `DocumentBuilder` by its name",
                "src/main.ts:10:16",
            ),
            (
                "NU0006 `swagger.SwaggerModule` of a namespace import of @nestjs/swagger is not supported in the bootstrap's code: import `SwaggerModule` by its name",
                "src/main.ts:11:1",
            ),
        ],
    );
}
