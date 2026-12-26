//! Applications on Fastify (M23, frontend/lib/fastify.mjs): the supported forms check, and
//! what the binary does not reproduce there is a located diagnostic with its exact
//! message (the negative controls of difftest/apps/sample-10-fastify, fastify-edge and
//! fastify-prefix).
//!
//! These need Node.js and `npm install` at the repository root.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const NO_INSTANCE: &str = "NU0006 `app.getHttpAdapter()` is not supported on Fastify: the adapter and the Fastify instance (`getInstance()`, its hooks, decorators and plugins) are not exposed";
const HOST: &str = "NU0006 the host of `app.listen()` on Fastify must be an IP address or 'localhost' written here (`app.listen(port, '0.0.0.0')`): without one Fastify listens on `localhost` only, so what an unset host means depends on the environment";

/// `src/main.ts` with these arguments of `NestFactory.create()` after the module (line
/// 6, from column 75) and these statements (from line 7, column 3).
fn main_ts(create: &str, statements: &str) -> String {
    format!(
        "import {{ NestFactory }} from '@nestjs/core';\nimport {{ FastifyAdapter, NestFastifyApplication }} from '@nestjs/platform-fastify';\nimport {{ AppModule }} from './app.module';\n\nasync function bootstrap() {{\n  const app = await NestFactory.create<NestFastifyApplication>(AppModule, {create});\n  {statements}\n}}\nvoid bootstrap();\n"
    )
}

/// `src/app.module.ts`: these imports of `@nestjs/common` (line 1), this code (from line
/// 2) and these routes of a controller.
fn module_ts(names: &str, code: &str, routes: &str) -> String {
    format!(
        "import {{ Controller, Module, {names} }} from '@nestjs/common';\n{code}\n@Controller()\nexport class AppController {{\n{routes}\n}}\n@Module({{ controllers: [AppController] }})\nexport class AppModule {{}}\n"
    )
}

fn plain_module() -> String {
    module_ts("Get", "", "  @Get()\n  index() {\n    return 'x';\n  }")
}

fn check(app: &Path, main: &str, module: &str) -> Vec<(String, String)> {
    for (path, text) in [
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
    assert_eq!(output.status.success(), found.is_empty(), "{stderr}");
    found
}

fn scratch(name: &str) -> PathBuf {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fastify-{name}"));
    let _ = std::fs::remove_dir_all(&app);
    app
}

/// Exactly these diagnostics, in this order.
fn refused(name: &str, main: &str, module: &str, expected: &[(&str, &str)]) {
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(message, at)| ((*message).to_owned(), (*at).to_owned()))
        .collect();
    assert_eq!(check(&scratch(name), main, module), expected, "{name}");
}

#[test]
fn supported_forms_check() {
    let module = module_ts(
        "CanActivate, ExecutionContext, Get, Injectable, Param, Req, UseGuards",
        "import type { FastifyRequest } from 'fastify';\n@Injectable()\nclass G implements CanActivate {\n  canActivate(context: ExecutionContext): boolean {\n    const request = context.switchToHttp().getRequest<FastifyRequest>();\n    const { url } = request;\n    const other = context.switchToHttp().getRequest();\n    other.user = { url, host: request.hostname, cookies: other.cookies, path: other.path };\n    return context.switchToHttp().getResponse().statusCode === 200;\n  }\n}",
        "  @UseGuards(G)\n  @Get('a/:id')\n  a(@Param('id') id: string, @Req() request: FastifyRequest) {\n    return [id, request.originalUrl];\n  }",
    );
    for (i, create) in [
        "new FastifyAdapter()",
        "new FastifyAdapter({}), { logger: ['error'], cors: false, bodyParser: true }",
    ]
    .into_iter()
    .enumerate()
    {
        for (j, listen) in [
            "app.listen(4000)",
            "app.listen(process.env.PORT ?? 4000, '::')",
            "app.listen(4000, 'localhost', () => console.log('up'))",
        ]
        .into_iter()
        .enumerate()
        {
            let main = main_ts(
                create,
                &format!("app.setGlobalPrefix('api', {{ exclude: ['a'] }});\n  await {listen};"),
            );
            refused(&format!("supported-{i}-{j}"), &main, &module, &[]);
        }
    }
}

#[test]
fn adapter_and_create_options_are_refused() {
    for (name, create, message, at) in [
        (
            "logger",
            "new FastifyAdapter({ logger: true })",
            "NU0006 the option `logger` of `new FastifyAdapter()` is not supported yet: Fastify's defaults are reproduced",
            "src/main.ts:6:96",
        ),
        (
            "quoted",
            "new FastifyAdapter({ 'trustProxy': true })",
            "NU0006 the option `trustProxy` of `new FastifyAdapter()` is not supported yet: Fastify's defaults are reproduced",
            "src/main.ts:6:96",
        ),
        (
            "instance",
            "new FastifyAdapter(JSON.parse('{}'))",
            "NU0006 `new FastifyAdapter()` takes no Fastify instance and no options known only at run time here: Fastify's defaults are reproduced",
            "src/main.ts:6:94",
        ),
        (
            "cors",
            "new FastifyAdapter(), { cors: true }",
            "NU0006 the option `cors` of `NestFactory.create()` is not supported on Fastify yet: CORS is reproduced as the `cors` package of Express answers, not as @fastify/cors does",
            "src/main.ts:6:99",
        ),
        (
            "raw-body",
            "new FastifyAdapter(), { rawBody: true }",
            "NU0006 the option `rawBody` of `NestFactory.create()` is not supported on Fastify yet: `request.rawBody` is reproduced for Express's body parsers",
            "src/main.ts:6:99",
        ),
        (
            "body-parser",
            "new FastifyAdapter(), { bodyParser: false }",
            "NU0006 the option `bodyParser` of `NestFactory.create()` is not supported on Fastify yet: Nest's body parsers on Fastify always run",
            "src/main.ts:6:99",
        ),
        (
            "force-close",
            "new FastifyAdapter(), { forceCloseConnections: true }",
            "NU0006 the option `forceCloseConnections` of `NestFactory.create()` is not supported on Fastify yet: how Fastify closes its connections is not reproduced",
            "src/main.ts:6:99",
        ),
    ] {
        refused(
            name,
            &main_ts(create, "await app.listen(4000);"),
            &plain_module(),
            &[(message, at)],
        );
    }
    refused(
        "adapter-variable",
        &main_ts("adapter", "await app.listen(4000);").replace(
            "async function",
            "const adapter: FastifyAdapter = JSON.parse('{}');\nasync function",
        ),
        &plain_module(),
        &[(
            "NU0006 an HTTP adapter other than `new ExpressAdapter()` or `new FastifyAdapter()` written here (`NestFactory.create(AppModule, adapter, options)`) is not supported",
            "src/main.ts:7:21",
        )],
    );
}

#[test]
fn calls_of_the_application_are_refused() {
    for (name, statement, message, at) in [
        (
            "register",
            "await app.register(null as never);",
            "NU0006 `app.register()` is not supported on Fastify: Fastify plugins run code of npm packages that nest-ultrafast does not translate",
            "src/main.ts:7:9",
        ),
        (
            "inject",
            "await app.inject('/');",
            "NU0006 `app.inject()` is not supported on Fastify: Fastify's `inject()` is for tests",
            "src/main.ts:7:9",
        ),
        (
            "use",
            "app.use((req: any, res: any, next: any) => { next(); });",
            "NU0006 `app.use()` is not supported on Fastify: middleware on Fastify runs through @fastify/middie on Node's own request and response, which is not reproduced",
            "src/main.ts:7:3",
        ),
        (
            "enable-cors",
            "app.enableCors();",
            "NU0006 `app.enableCors()` is not supported on Fastify: CORS is reproduced as the `cors` package of Express answers, not as @fastify/cors does",
            "src/main.ts:7:3",
        ),
        (
            "use-body-parser",
            "app.useBodyParser('application/json');",
            "NU0006 `app.useBodyParser()` is not supported on Fastify: only the body parsers Nest registers on Fastify itself are reproduced",
            "src/main.ts:7:3",
        ),
        (
            "static",
            "app.useStaticAssets({ root: 'public' });",
            "NU0006 the option `root` of `app.useStaticAssets()` must be an absolute path here (with another one @fastify/static fails the start)",
            "src/main.ts:7:31",
        ),
        (
            "views",
            "app.setViewEngine({ engine: {} } as any);",
            "NU0006 the `engine` of `app.setViewEngine()` is empty: `{ handlebars }` is supported",
            "src/main.ts:7:31",
        ),
        (
            "shutdown",
            "app.enableShutdownHooks();",
            "NU0006 `app.enableShutdownHooks()` is not supported on Fastify: how Fastify closes its connections is not reproduced",
            "src/main.ts:7:3",
        ),
        (
            "instance-hook",
            "app.getHttpAdapter().getInstance().addHook('onRequest', async () => {});",
            NO_INSTANCE,
            "src/main.ts:7:3",
        ),
        (
            "instance-const",
            "const fastify = app.getHttpAdapter().getInstance();",
            NO_INSTANCE,
            "src/main.ts:7:19",
        ),
        (
            "prefix",
            "app.setGlobalPrefix('api//v1');",
            "NU0006 a global prefix with `//` is not supported on Fastify yet: find-my-way matches both slashes there",
            "src/main.ts:7:23",
        ),
        (
            "listen-options",
            "await app.listen({ port: 4000 });",
            "NU0006 an options object of `app.listen()` is not supported on Fastify yet: it takes a port and a host here",
            "src/main.ts:7:20",
        ),
        (
            "host-name",
            "await app.listen(4000, 'example.com');",
            HOST,
            "src/main.ts:7:26",
        ),
        (
            "host-env",
            "await app.listen(4000, process.env.HOST ?? '0.0.0.0');",
            HOST,
            "src/main.ts:7:26",
        ),
    ] {
        refused(
            name,
            &main_ts("new FastifyAdapter()", statement),
            &plain_module(),
            &[(message, at)],
        );
    }
}

#[test]
fn decorators_and_paths_are_refused() {
    let main = main_ts("new FastifyAdapter()", "await app.listen(4000);");
    for (name, names, code, route, message, at) in [
        (
            "res",
            "Get, Res",
            "import type { FastifyReply } from 'fastify';",
            "  @Get()\n  a(@Res() reply: FastifyReply) {\n    reply.send('x');\n  }",
            "NU0003 `@Res()` is not supported on Fastify yet: what a handler does with Fastify's reply is not reproduced",
            "src/app.module.ts:6:5",
        ),
        (
            "render",
            "Get, Render",
            "",
            "  @Get()\n  @Render('index.hbs')\n  a() {\n    return {};\n  }",
            "NU0001 `@Render('index.hbs')` without `app.setViewEngine()` in the bootstrap is not supported on Fastify: Node answers its route with a 500 (Fastify's reply has no `view()` then)",
            "src/app.module.ts:6:11",
        ),
        (
            "sse",
            "Sse",
            "import { of } from 'rxjs';",
            "  @Sse('events')\n  a() {\n    return of({ data: 1 });\n  }",
            "NU0001 `@Sse()` is not supported on Fastify yet",
            "src/app.module.ts:5:3",
        ),
        (
            "route-config",
            "Get",
            "import { RouteConfig } from '@nestjs/platform-fastify';",
            "  @Get()\n  @RouteConfig({ a: 1 })\n  a() {\n    return 'x';\n  }",
            "NU0001 `@RouteConfig` is not supported yet",
            "src/app.module.ts:6:3",
        ),
        (
            "route-constraints",
            "Get",
            "import { RouteConstraints } from '@nestjs/platform-fastify';",
            "  @Get()\n  @RouteConstraints({ version: '1' })\n  a() {\n    return 'x';\n  }",
            "NU0001 `@RouteConstraints` is not supported yet",
            "src/app.module.ts:6:3",
        ),
        (
            "slashes",
            "Get",
            "",
            "  @Get('a//b')\n  a() {\n    return 'x';\n  }",
            "NU0002 a route path with `//` is not supported on Fastify yet: find-my-way matches both slashes there",
            "src/app.module.ts:5:8",
        ),
        (
            "declared-twice",
            "Get",
            "",
            "  @Get('a/:x')\n  a() {\n    return 'x';\n  }\n  @Get('a/:y')\n  b() {\n    return 'x';\n  }",
            "NU0002 the route `GET /a/:y` is declared twice for Fastify's router (as `/a/:x` before): Nest's start fails there (`Method 'GET' already declared for route ...`)",
            "src/app.module.ts:10:3",
        ),
        (
            "platform-express",
            "Get",
            "import { FileInterceptor } from '@nestjs/platform-express';\nexport const used = FileInterceptor;",
            "  @Get()\n  a() {\n    return 'x';\n  }",
            "NU0010 `@nestjs/platform-express` is not supported in an application on Fastify: it is the Express adapter",
            "src/app.module.ts:2:33",
        ),
        (
            "swagger",
            "Get",
            "import { SwaggerModule } from '@nestjs/swagger';\nexport const used = 1;",
            "  @Get()\n  a() {\n    return 'x';\n  }",
            "NU0010 `SwaggerModule` of @nestjs/swagger is not supported on Fastify yet: its pages are reproduced as Express serves them",
            "src/app.module.ts:2:10",
        ),
        (
            "cookie-parser",
            "Get",
            "import cookieParser from 'cookie-parser';\nexport const used = 1;",
            "  @Get()\n  a() {\n    return 'x';\n  }",
            "NU0010 `cookie-parser` is not supported in an application on Fastify: it works on Express's request and response",
            "src/app.module.ts:2:26",
        ),
    ] {
        refused(
            name,
            &main,
            &module_ts(names, code, route),
            &[(message, at)],
        );
    }
}

/// Express's support does not come in by another way than an import of the package: every
/// form a symbol can take through the application's files, each with where the application
/// uses it. `src/lib.ts` and `src/two.ts` are files of the application.
#[test]
fn express_only_packages_are_refused_by_any_import() {
    const LIMITS: &str = "ThrottlerModule.forRoot([{ ttl: 1000, limit: 2 }])";
    const FROM: &str = "export { ThrottlerModule, ThrottlerGuard } from '@nestjs/throttler';";
    const STAR: &str = "export * from '@nestjs/throttler';";
    const WHY: &str = "is not supported in an application on Fastify: its guard is reproduced on Express's request and response";
    let package = format!("NU0010 `@nestjs/throttler` {WHY}");
    let module = format!("NU0010 `ThrottlerModule` of @nestjs/throttler {WHY}");
    let guard = format!("NU0010 `ThrottlerGuard` of @nestjs/throttler {WHY}");
    let hbs = "NU0010 `hbs` is not supported in an application on Fastify: it renders the views of Express (`app.setViewEngine()` takes `handlebars` on Fastify)".to_owned();
    let imports =
        |list: &str| format!("@Module({{ imports: [{list}] }})\nexport class Limits {{}}");
    let main = main_ts("new FastifyAdapter()", "await app.listen(4000);");
    let route = "  @Get()\n  a() {\n    return 'x';\n  }";
    for (name, code, lib, two, expected) in [
        ("from", format!("import {{ ThrottlerModule }} from './lib';\n{}", imports(LIMITS)), FROM, "", vec![(&module, "src/app.module.ts:3:21")]),
        ("star", format!("import {{ ThrottlerModule }} from './lib';\n{}", imports(LIMITS)), "export * from './two';", STAR, vec![(&module, "src/app.module.ts:3:21")]),
        (
            "renamed",
            format!("import {{ Limited as L }} from './lib';\n{}", imports("L.forRoot([])")),
            "export { ThrottlerModule as Limited } from '@nestjs/throttler';",
            "",
            vec![(&module, "src/app.module.ts:3:21")],
        ),
        (
            "namespace",
            format!("import * as lib from './lib';\n{}", imports(&format!("lib.{LIMITS}"))),
            FROM,
            "",
            vec![(&module, "src/app.module.ts:3:21")],
        ),
        (
            "star-as",
            format!("import {{ t }} from './lib';\n{}", imports(&format!("t.{LIMITS}"))),
            "export * as t from '@nestjs/throttler';",
            "",
            vec![(&module, "src/app.module.ts:3:21")],
        ),
        // A base class, a decorator and an element of the file's namespace.
        ("base", "import { ThrottlerGuard } from './lib';\nexport class G extends ThrottlerGuard {}".to_owned(), STAR, "", vec![(&guard, "src/app.module.ts:3:24")]),
        ("element", "import * as lib from './lib';\nexport const g = lib['ThrottlerGuard'];".to_owned(), STAR, "", vec![(&guard, "src/app.module.ts:3:18")]),
        // Where a file of the application imports the package, only there.
        ("import-export", format!("import {{ ThrottlerModule }} from './lib';\n{}", imports(LIMITS)), "import { ThrottlerModule } from '@nestjs/throttler';\nexport { ThrottlerModule };", "", vec![(&package, "src/lib.ts:1:33")]),
        // A helper in a file of its own: the use is in the helper.
        (
            "helper",
            "import { guard } from './lib';\nexport const g = guard;".to_owned(),
            "import { ThrottlerGuard } from './two';\nexport const guard = () => ThrottlerGuard;",
            FROM,
            vec![(&guard, "src/lib.ts:2:28")],
        ),
        ("equals", "import t = require('@nestjs/throttler');\nexport const g = t.ThrottlerGuard;".to_owned(), "", "", vec![(&package, "src/app.module.ts:2:20")]),
        ("equals-lib", "import lib = require('./lib');\nexport const g = lib.ThrottlerGuard;".to_owned(), FROM, "", vec![(&guard, "src/app.module.ts:3:18")]),
        // A file only `import x = require()` loads is read too.
        ("equals-lib-import", "import lib = require('./lib');\nexport const g = lib.g;".to_owned(), "import { ThrottlerGuard } from '@nestjs/throttler';\nexport const g = ThrottlerGuard;", "", vec![(&package, "src/lib.ts:1:32")]),
        ("dynamic", "export async function f() {\n  const { ThrottlerGuard } = await import('@nestjs/throttler');\n  return ThrottlerGuard;\n}".to_owned(), "", "", vec![(&package, "src/app.module.ts:3:43")]),
        ("dynamic-lib", "export async function f() {\n  const { ThrottlerGuard: G } = await import('./lib.js');\n  return G;\n}".to_owned(), STAR, "", vec![(&guard, "src/app.module.ts:3:11")]),
        ("dynamic-member", "export async function f() {\n  return (await import('./lib.js')).ThrottlerGuard;\n}".to_owned(), STAR, "", vec![(&guard, "src/app.module.ts:3:10")]),
        ("require", "export function f() {\n  return require('@nestjs/throttler');\n}".to_owned(), "", "", vec![(&package, "src/app.module.ts:3:18")]),
        ("require-lib", "export function f() {\n  return require('./lib');\n}".to_owned(), "export { ThrottlerGuard } from '@nestjs/throttler';", "", vec![(&guard, "src/app.module.ts:3:18")]),
        // The package by a path of its own.
        ("subpath", "import { ThrottlerGuard } from '@nestjs/throttler/dist/throttler.guard';\nexport const g = ThrottlerGuard;".to_owned(), "", "", vec![(&package, "src/app.module.ts:2:32")]),
        // A package without types of its own.
        (
            "untyped",
            "import { h } from './lib';\nexport const g = h;".to_owned(),
            "// @ts-ignore\nimport hbs from 'hbs';\nexport const h = hbs;",
            "",
            vec![(&hbs, "src/lib.ts:2:17")],
        ),
        // Types, and a re-export nothing uses, are none.
        (
            "types",
            "import { ThrottlerModuleOptions, ThrottlerGuard, ThrottlerStorage, helper } from './lib';\nimport type { AuthGuard } from '@nestjs/passport';\nimport { Request } from 'express';\nimport * as express from 'express';\nimport e = require('express');\nexport type T = [ThrottlerModuleOptions, ThrottlerGuard, typeof ThrottlerGuard, typeof AuthGuard, Request, express.Response, e.Request];\nexport abstract class S implements ThrottlerStorage {\n  increment!: ThrottlerStorage['increment'];\n}\nexport const h = helper;".to_owned(),
            "export * from '@nestjs/throttler';\nexport type { ThrottlerOptions } from '@nestjs/throttler';\nexport const helper = 1;",
            "",
            vec![],
        ),
    ] {
        let app = scratch(&format!("import-{name}"));
        std::fs::create_dir_all(app.join("src")).unwrap();
        for (file, text) in [("src/lib.ts", lib), ("src/two.ts", two)] {
            if !text.is_empty() {
                std::fs::write(app.join(file), text).unwrap();
            }
        }
        let expected: Vec<(String, String)> = expected
            .into_iter()
            .map(|(message, at)| (message.clone(), at.to_owned()))
            .collect();
        assert_eq!(check(&app, &main, &module_ts("Get", &code, route)), expected, "{name}");
    }
}

/// The other packages and `SwaggerModule`, through `export *` of a file of the application.
#[test]
fn every_express_only_package_is_refused_through_another_file() {
    let main = main_ts("new FastifyAdapter()", "await app.listen(4000);");
    let route = "  @Get()\n  a() {\n    return 'x';\n  }";
    for (export, name, message) in [
        (
            "export * from '@nestjs/serve-static';",
            "ServeStaticModule",
            "`ServeStaticModule` of @nestjs/serve-static is not supported in an application on Fastify: its static files are reproduced as Express serves them",
        ),
        (
            "export * from '@nestjs/passport';",
            "PassportStrategy",
            "`PassportStrategy` of @nestjs/passport is not supported in an application on Fastify: its guards are reproduced on Express's request and response",
        ),
        (
            "export * from '@nestjs/platform-express';",
            "FileInterceptor",
            "`FileInterceptor` of @nestjs/platform-express is not supported in an application on Fastify: it is the Express adapter",
        ),
        (
            "export * from '@nestjs/cache-manager';",
            "CacheInterceptor",
            "`CacheInterceptor` of @nestjs/cache-manager is not supported in an application on Fastify: its interceptor is reproduced on Express's request and response",
        ),
        (
            "export * from '@nestjs/observe';",
            "createObserveModule",
            "`createObserveModule` of @nestjs/observe is not supported in an application on Fastify: its request lines are reproduced for Express",
        ),
        (
            "export * from '@nestjs/platform-fastify/multipart';",
            "FileInterceptor",
            "`FileInterceptor` of @nestjs/platform-fastify/multipart is not supported in an application on Fastify: file uploads on Fastify are not reproduced",
        ),
        (
            "export { json } from 'express';",
            "json",
            "`json` of express is not supported in an application on Fastify: its functions work on Express's request and response",
        ),
        (
            "export { json } from 'body-parser';",
            "json",
            "`json` of body-parser is not supported in an application on Fastify: its parsers work on Express's request and response",
        ),
        (
            "export { default as cookies } from 'cookie-parser';",
            "cookies",
            "`cookies` of cookie-parser is not supported in an application on Fastify: it works on Express's request and response",
        ),
        (
            "export { default as helmet } from 'helmet';",
            "helmet",
            "`helmet` of helmet is not supported in an application on Fastify: it works on Express's request and response",
        ),
        (
            "export { memoryStorage } from 'multer';",
            "memoryStorage",
            "`memoryStorage` of multer is not supported in an application on Fastify: its storages are for the upload interceptors of @nestjs/platform-express",
        ),
        (
            "export { ExtractJwt } from 'passport-jwt';",
            "ExtractJwt",
            "`ExtractJwt` of passport-jwt is not supported in an application on Fastify: its strategies run on Express's request and response",
        ),
        (
            "export { Strategy } from 'passport-local';",
            "Strategy",
            "`Strategy` of passport-local is not supported in an application on Fastify: its strategies run on Express's request and response",
        ),
        (
            "export { fastify } from 'fastify';",
            "fastify",
            "`fastify` of fastify is not supported in an application on Fastify: code that calls Fastify itself is not translated",
        ),
        (
            "export * from '@nestjs/swagger';",
            "SwaggerModule",
            "`SwaggerModule` of @nestjs/swagger is not supported on Fastify yet: its pages are reproduced as Express serves them",
        ),
    ] {
        let app = scratch("through");
        std::fs::create_dir_all(app.join("src")).unwrap();
        std::fs::write(app.join("src/lib.ts"), export).unwrap();
        let code = format!("import {{ {name} }} from './lib';\nexport const used = {name};");
        assert_eq!(
            check(&app, &main, &module_ts("Get", &code, route)),
            [(
                format!("NU0010 {message}"),
                "src/app.module.ts:3:21".to_owned()
            )],
            "{export}"
        );
    }
    // The decorators of @nestjs/swagger are accepted, whatever file they come from.
    let app = scratch("through");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("src/lib.ts"), "export * from '@nestjs/swagger';").unwrap();
    let module = module_ts(
        "Get",
        "import { ApiOperation } from './lib';",
        "  @ApiOperation({ summary: 'x' })\n  @Get()\n  a() {\n    return 'x';\n  }",
    );
    assert_eq!(check(&app, &main, &module), []);
}

/// An adapter the build cannot follow still says which framework the application runs on.
#[test]
fn an_adapter_in_a_const_is_fastify() {
    refused(
        "adapter-const",
        &main_ts("adapter", "await app.listen(4000);").replace(
            "const app",
            "const adapter = new FastifyAdapter();\n  const app",
        ),
        &module_ts(
            "Get",
            "import { ThrottlerGuard } from '@nestjs/throttler';\nexport const used = ThrottlerGuard;",
            "  @Get()\n  a() {\n    return 'x';\n  }",
        ),
        &[
            (
                "NU0010 `@nestjs/throttler` is not supported in an application on Fastify: its guard is reproduced on Express's request and response",
                "src/app.module.ts:2:32",
            ),
            (
                "NU0004 `new` is supported for classes of this application only",
                "src/main.ts:6:19",
            ),
            (
                "NU0006 an HTTP adapter other than `new ExpressAdapter()` or `new FastifyAdapter()` written here (`NestFactory.create(AppModule, adapter, options)`) is not supported",
                "src/main.ts:7:21",
            ),
        ],
    );
}

#[test]
fn members_of_the_request_are_refused() {
    let main = main_ts("new FastifyAdapter()", "await app.listen(4000);");
    for (name, statement, message, at) in [
        (
            "raw",
            "const url = request.raw.url;",
            "NU0004 `request.raw` of Fastify's request is not supported yet",
            "src/app.module.ts:7:17",
        ),
        (
            "log",
            "const { log } = request;",
            "NU0004 `request.log` of Fastify's request is not supported yet",
            "src/app.module.ts:7:13",
        ),
        (
            "id",
            "const id = request.id;",
            "NU0004 `request.id` of Fastify's request is not supported yet",
            "src/app.module.ts:7:16",
        ),
        (
            "write",
            "request.body = {};",
            "NU0004 assigning `request.body` is not supported",
            "src/app.module.ts:7:5",
        ),
        (
            "get",
            "const host = request.get('host');",
            "NU0004 `request.get()` is Express's: Fastify's request has no such method (read `request.headers`)",
            "src/app.module.ts:7:18",
        ),
    ] {
        let guard = format!(
            "@Injectable()\nclass G implements CanActivate {{\n  canActivate(context: ExecutionContext): boolean {{\n    const request = context.switchToHttp().getRequest();\n\n    {statement}\n    return true;\n  }}\n}}"
        )
        .replace("getRequest();\n\n", "getRequest();\n");
        let module = module_ts(
            "CanActivate, ExecutionContext, Get, Injectable, UseGuards",
            &format!("\n{guard}").replacen('\n', "", 1),
            "  @UseGuards(G)\n  @Get()\n  a() {\n    return 'x';\n  }",
        );
        refused(
            name,
            &main,
            &module,
            &[(message, &at.replace(":7:", ":6:"))],
        );
    }
}

/// Nest's packages are copied beside the application, one with another version in its
/// package.json.
#[test]
fn the_adapter_needs_12_6_2_of_nests_packages() {
    let modules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../node_modules/@nestjs");
    for (package, version, refused) in [
        ("platform-fastify", "12.6.1", true),
        ("core", "12.6.1", true),
        ("common", "12.6.1", true),
        ("platform-fastify", "12.6.2", false),
        ("core", "12.6.2", false),
        ("common", "12.6.2", false),
    ] {
        let app = scratch(&format!("floor-{package}-{version}"));
        for name in ["core", "common", "platform-fastify"] {
            let to = app.join("node_modules/@nestjs").join(name);
            copy_dir(&modules.join(name), &to);
            if name == package {
                let manifest = to.join("package.json");
                let mut json: serde_json::Value =
                    serde_json::from_str(&std::fs::read_to_string(&manifest).unwrap()).unwrap();
                json["version"] = version.into();
                std::fs::write(&manifest, json.to_string()).unwrap();
            }
        }
        let expected = if refused {
            vec![(
                format!(
                    "NU0010 `new FastifyAdapter()` is not supported with this release: @nestjs/{package} 12.6.1, before 12.6.2, answers malformed URLs, unmatched routes, forms and a 205 in other ways, which nest-ultrafast does not reproduce: update Nest's packages to 12.6.2 or later"
                ),
                "src/main.ts:6:75".to_owned(),
            )]
        } else {
            Vec::new()
        };
        let main = main_ts("new FastifyAdapter()", "await app.listen(4000);");
        assert_eq!(
            check(&app, &main, &plain_module()),
            expected,
            "{package} {version}"
        );
    }
}

/// `src/main.ts` with these statements (from line 10, column 3), the package handlebars
/// and `root`, a path.
fn plugins_ts(statements: &str) -> String {
    format!(
        "import {{ NestFactory }} from '@nestjs/core';\nimport {{ FastifyAdapter, NestFastifyApplication }} from '@nestjs/platform-fastify';\nimport handlebars from 'handlebars';\nimport * as all from 'handlebars';\nimport {{ join }} from 'node:path';\nimport {{ AppModule }} from './app.module';\nconst root = join(__dirname, '..', 'public');\nasync function bootstrap() {{\n  const app = await NestFactory.create<NestFastifyApplication>(AppModule, new FastifyAdapter());\n  {statements}\n  await app.listen(4000);\n}}\nvoid bootstrap();\n"
    )
}

#[test]
fn options_of_the_plugins_are_refused() {
    for (statements, message, at) in [
        (
            "app.useStaticAssets({ prefix: '/p/' } as any);",
            "NU0006 `app.useStaticAssets()` on Fastify needs a `root`: @fastify/static fails the start without one",
            "src/main.ts:10:23",
        ),
        (
            "app.useStaticAssets({ root: 'public' });",
            "NU0006 the option `root` of `app.useStaticAssets()` must be an absolute path here (with another one @fastify/static fails the start)",
            "src/main.ts:10:31",
        ),
        (
            "app.useStaticAssets({ root: [root] });",
            "NU0006 the option `root` of `app.useStaticAssets()` must be an absolute path here (with another one @fastify/static fails the start)",
            "src/main.ts:10:31",
        ),
        (
            "app.useStaticAssets({ root, prefix: '/p/*' });",
            "NU0006 the option `prefix` of `app.useStaticAssets()` must be a plain path here that starts with a slash, such as '/public/'",
            "src/main.ts:10:39",
        ),
        (
            "app.useStaticAssets({ root, prefix: '/p%20/' });",
            "NU0006 the option `prefix` of `app.useStaticAssets()` must be a plain path here that starts with a slash, such as '/public/'",
            "src/main.ts:10:39",
        ),
        (
            "app.useStaticAssets({ root, wildcard: false });",
            "NU0006 the option `wildcard: false` of `app.useStaticAssets()` is not supported on Fastify yet",
            "src/main.ts:10:31",
        ),
        (
            "app.useStaticAssets({ root, setHeaders: () => {} });",
            "NU0006 the option `setHeaders` of `app.useStaticAssets()` is not supported on Fastify yet",
            "src/main.ts:10:31",
        ),
        (
            "app.useStaticAssets({ root, list: true });",
            "NU0006 the option `list` of `app.useStaticAssets()` is not supported on Fastify yet",
            "src/main.ts:10:31",
        ),
        (
            "app.useStaticAssets({ root, preCompressed: true });",
            "NU0006 the option `preCompressed` of `app.useStaticAssets()` is not supported on Fastify yet",
            "src/main.ts:10:31",
        ),
        (
            "app.useStaticAssets({ root, index: 'a.html' });",
            "NU0006 the option `index` of `app.useStaticAssets()` must be `false` or an array of names (with a string, @fastify/static finds the index of `/dir/` but not of `/dir`)",
            "src/main.ts:10:38",
        ),
        (
            "app.useStaticAssets({ root, maxAge: '1d' });",
            "NU0006 the option `maxAge` of `app.useStaticAssets()` must be a number of milliseconds (strings such as '1d' are not supported yet)",
            "src/main.ts:10:39",
        ),
        (
            "app.useStaticAssets({ root, etag: process.env.X === '1' });",
            "NU0006 the option `etag` of `app.useStaticAssets()`: `process.env.X === '1'` is not a literal (it must be known when the application is built)",
            "src/main.ts:10:37",
        ),
        (
            "app.useStaticAssets({ root, dotfiles: 'maybe' as any });",
            "NU0006 the option `dotfiles` of `app.useStaticAssets()` must be 'allow', 'deny' or 'ignore'",
            "src/main.ts:10:41",
        ),
        (
            "app.useStaticAssets({ root, extensions: 'html' as any });",
            "NU0006 the option `extensions` of `app.useStaticAssets()` must be an array of strings",
            "src/main.ts:10:43",
        ),
        (
            "app.useStaticAssets({ root });\n  app.useStaticAssets({ root, prefix: '/b/' });",
            "NU0006 a second `app.useStaticAssets()` without `decorateReply: false` is not supported on Fastify: @fastify/static decorates the reply once (`The decorator 'sendFile' has already been added!`)",
            "src/main.ts:11:3",
        ),
        (
            "app.useStaticAssets({ root, prefix: '/b' });\n  app.useStaticAssets({ root, prefix: '/b/', decorateReply: false });",
            "NU0006 a second `app.useStaticAssets()` with the prefix `/b/` is not supported: Fastify's router takes one route `/b/*`",
            "src/main.ts:11:39",
        ),
        (
            "app.setViewEngine('hbs');",
            "NU0006 `app.setViewEngine()` takes no string on Fastify (`{ engine: { handlebars }, templates }`): Nest ends the process there (`setViewEngine() doesn't support a string argument.`)",
            "src/main.ts:10:21",
        ),
        (
            "app.setViewEngine({ engine: { ejs: handlebars } });",
            "NU0006 the view engine `ejs` is not supported on Fastify: only `handlebars` is",
            "src/main.ts:10:33",
        ),
        (
            "app.setViewEngine({ engine: { handlebars: all } });",
            "NU0006 the engine `handlebars` must be the package's default import here (`import handlebars from 'handlebars'`)",
            "src/main.ts:10:45",
        ),
        (
            "app.setViewEngine({ engine: { handlebars: require('handlebars') } });",
            "NU0006 the engine `handlebars` must be the package's default import here (`import handlebars from 'handlebars'`)",
            "src/main.ts:10:45",
        ),
        (
            "app.setViewEngine({ engine: { handlebars }, templates: [root] } as any);",
            "NU0006 the `templates` of `app.setViewEngine()` must be one path here",
            "src/main.ts:10:58",
        ),
        (
            "app.setViewEngine({ engine: { handlebars }, templates: process.env.T });",
            "NU0006 the `templates` of `app.setViewEngine()`: `process.env.T` is not a literal (it must be known when the application is built)",
            "src/main.ts:10:58",
        ),
        (
            "app.setViewEngine({ engine: { handlebars }, layout: 'l' });",
            "NU0006 the option `layout` of `app.setViewEngine()` is not supported on Fastify yet",
            "src/main.ts:10:47",
        ),
        (
            "app.setViewEngine({ engine: { handlebars }, options: {} });",
            "NU0006 the option `options` of `app.setViewEngine()` is not supported on Fastify yet",
            "src/main.ts:10:47",
        ),
        (
            "app.setViewEngine({ engine: { handlebars }, production: true });",
            "NU0006 the option `production` of `app.setViewEngine()` is not supported on Fastify yet",
            "src/main.ts:10:47",
        ),
        (
            "app.setViewEngine({ engine: { handlebars }, maxCache: 5 });",
            "NU0006 the option `maxCache` of `app.setViewEngine()` is not supported on Fastify yet",
            "src/main.ts:10:47",
        ),
        (
            "app.setViewEngine({ templates: root } as any);",
            "NU0006 `app.setViewEngine()` on Fastify needs an `engine` (`{ handlebars }`)",
            "src/main.ts:10:21",
        ),
        (
            "app.setViewEngine({ engine: { handlebars } });\n  app.setViewEngine({ engine: { handlebars } });",
            "NU0006 a second `app.setViewEngine()` is not supported on Fastify: @fastify/view decorates the reply once (`The decorator 'view' has already been added!`)",
            "src/main.ts:11:3",
        ),
        (
            "handlebars.registerHelper('x', () => 'x');\n  app.setViewEngine({ engine: { handlebars } });",
            "NU0010 `handlebars.registerHelper()` is code of the package handlebars: calling it is not supported",
            "src/main.ts:10:3",
        ),
    ] {
        refused(
            "plugin-options",
            &plugins_ts(statements),
            &plain_module(),
            &[(message, at)],
        );
    }
}

/// The build parses the views that routes name, where @fastify/view finds them. A view
/// that is not there (the last one) is no error, and `layout.hbs` has no meaning.
#[test]
fn views_are_checked() {
    let main = plugins_ts(
        "app.setViewEngine({ engine: { handlebars }, templates: join(__dirname, '..', 'views') });",
    );
    for (render, file, view, message, at) in [
        (
            "@Render('a')",
            "views/a.hbs",
            "{{> nav}}",
            "NU0010 not supported in a view yet: a partial (`{{> nav}}`)",
            "views/a.hbs:1:1",
        ),
        (
            "@Render('a')",
            "views/a.hbs",
            "x\n{{#if}}",
            "NU0010 Handlebars cannot parse this view: Expecting 'COMMENT', 'CONTENT', 'OPEN_RAW_BLOCK', 'OPEN_BLOCK', 'OPEN_INVERSE', 'OPEN_INVERSE_CHAIN', 'INVERSE', 'OPEN_ENDBLOCK', 'OPEN', 'OPEN_UNESCAPED', 'OPEN_PARTIAL', 'OPEN_PARTIAL_BLOCK', got 'EOF'",
            "views/a.hbs:2:1",
        ),
        (
            "@Render('a.html')",
            "views/a.html",
            "{{a b}}",
            "NU0010 not supported in a view yet: a call of the helper `a` with arguments",
            "views/a.html:1:1",
        ),
        (
            "@Render('')",
            "views/x.hbs",
            "",
            "NU0001 `@Render()` takes the name of a view here, a non-empty string literal",
            "src/app.module.ts:6:11",
        ),
        ("@Render('gone')", "views/layout.hbs", "{{> nav}}", "", ""),
    ] {
        let app = scratch("plugin-views");
        std::fs::create_dir_all(app.join("views")).unwrap();
        std::fs::write(app.join(file), view).unwrap();
        let module = module_ts(
            "Get, Render",
            "",
            &format!("  @Get()\n  {render}\n  index() {{\n    return {{}};\n  }}"),
        );
        let expected: Vec<(String, String)> = [(message, at)]
            .iter()
            .filter(|(message, _)| !message.is_empty())
            .map(|(message, at)| ((*message).to_owned(), (*at).to_owned()))
            .collect();
        assert_eq!(check(&app, &main, &module), expected, "{render} {view}");
    }
}

/// The releases of the packages that Nest loads for the two calls, at their floors and one
/// release before.
#[test]
fn the_plugins_need_their_releases() {
    let modules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../node_modules");
    let names = [
        "@nestjs/platform-fastify",
        "@fastify/static",
        "@fastify/send",
        "@fastify/view",
        "handlebars",
        "mime",
    ];
    for (package, version, message) in [
        (
            "@fastify/static",
            "10.1.9",
            "NU0010 @fastify/static 10.1.9 is installed; nest-ultrafast supports >=10.1.10 <11.0.0",
        ),
        ("@fastify/static", "10.1.10", ""),
        (
            "@fastify/static",
            "11.0.0",
            "NU0010 @fastify/static 11.0.0 is installed; nest-ultrafast supports >=10.1.10 <11.0.0",
        ),
        (
            "@fastify/send",
            "4.2.0",
            "NU0010 @fastify/static runs @fastify/send 4.2.0, which nest-ultrafast does not reproduce: it supports @fastify/send >=4.2.1 <5.0.0",
        ),
        (
            "mime",
            "3.0.1",
            "NU0010 @fastify/static runs mime 3.0.1, which nest-ultrafast does not reproduce: it supports mime 3.0.0",
        ),
        (
            "@fastify/view",
            "9.1.0",
            "NU0010 @fastify/view 9.1.0 is installed; nest-ultrafast supports >=10.0.0 <11.0.0, >=11.0.0 <12.0.0, >=12.0.0 <13.0.0",
        ),
        ("@fastify/view", "10.0.0", ""),
        (
            "@fastify/view",
            "13.0.0",
            "NU0010 @fastify/view 13.0.0 is installed; nest-ultrafast supports >=10.0.0 <11.0.0, >=11.0.0 <12.0.0, >=12.0.0 <13.0.0",
        ),
        (
            "handlebars",
            "4.7.5",
            "NU0010 handlebars 4.7.5 is installed; nest-ultrafast supports >=4.7.6 <5.0.0",
        ),
        ("handlebars", "4.7.6", ""),
    ] {
        let app = scratch(&format!(
            "floor-{}-{version}",
            package.replace(['@', '/'], "")
        ));
        for name in names {
            let to = app.join("node_modules").join(name);
            let from = modules.join(name);
            copy_dir(&from, &to);
            if name == package {
                let manifest = to.join("package.json");
                let mut json: serde_json::Value =
                    serde_json::from_str(&std::fs::read_to_string(&manifest).unwrap()).unwrap();
                json["version"] = version.into();
                std::fs::write(&manifest, json.to_string()).unwrap();
            }
        }
        let main = plugins_ts(
            "app.useStaticAssets({ root });\n  app.setViewEngine({ engine: { handlebars } });",
        );
        let expected: Vec<(String, String)> = [message]
            .iter()
            .filter(|message| !message.is_empty())
            .map(|message| {
                let line = if ["@fastify/view", "handlebars"].contains(&package) {
                    11
                } else {
                    10
                };
                ((*message).to_owned(), format!("src/main.ts:{line}:3"))
            })
            .collect();
        assert_eq!(
            check(&app, &main, &plain_module()),
            expected,
            "{package} {version}"
        );
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if source.is_dir() {
            copy_dir(&source, &target);
        } else {
            std::fs::copy(&source, &target).unwrap();
        }
    }
}
