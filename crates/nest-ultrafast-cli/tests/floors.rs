//! The floors of the version policy (frontend/lib/versions.mjs): Nest core 12.0.0 and
//! @nestjs/swagger 12.1.2 are accepted, and each form whose behaviour a later release
//! inside the range changed (`FIXED_IN`) is a located diagnostic under an older installed
//! release, naming both versions, and accepted from the fixing release on. What the
//! runtime reproduces per release (`MODELLED_IN`) reaches it as the `releases` record.
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript and the
//! `@nestjs/*` type declarations); the installed versions are faked with a
//! `node_modules/<package>/package.json` in each scratch app.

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

/// One directory per test and version: the tests run in parallel.
fn scratch_app(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    for (path, text) in files {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    app
}

fn package_json(name: &str, version: &str) -> String {
    format!(r#"{{ "name": "{name}", "version": "{version}", "types": "index.d.ts" }}"#)
}

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const HEALTH_MODULE: &str = "import { Controller, Get, Module } from '@nestjs/common';\n\n@Controller('health')\nexport class HealthController {\n  @Get()\n  check() {\n    return 'ok';\n  }\n}\n\n@Module({ controllers: [HealthController] })\nexport class AppModule {}\n";
const CORE_TYPES: &str = "export declare class NestFactory { static create(module: unknown): Promise<import('@nestjs/common').INestApplication>; }\n";

fn prefix_app(name: &str, core: &str, main: &str) -> (bool, String) {
    let core = package_json("@nestjs/core", core);
    let app = scratch_app(
        name,
        &[
            ("tsconfig.json", TSCONFIG),
            ("src/main.ts", main),
            ("src/app.module.ts", HEALTH_MODULE),
            ("node_modules/@nestjs/core/package.json", &core),
            ("node_modules/@nestjs/core/index.d.ts", CORE_TYPES),
        ],
    );
    let (success, _, stderr) = nest_ultrafast(&["check", "--app", app.to_str().unwrap()]);
    (success, stderr)
}

fn prefix_main(exclude: &str) -> String {
    format!(
        "import {{ RequestMethod }} from '@nestjs/common';\nimport {{ NestFactory }} from '@nestjs/core';\nimport {{ AppModule }} from './app.module';\n\nasync function bootstrap() {{\n  const app = await NestFactory.create(AppModule);\n  app.setGlobalPrefix('api', {{ exclude: [{exclude}] }});\n  await app.listen(3000);\n}}\nbootstrap();\n"
    )
}

/// Before @nestjs/core 12.6.1, an excluded path of `app.setGlobalPrefix()` that ends with
/// `/` (or is empty) is compiled as written, so it excludes other routes than the path
/// without it that 12.6.1 and later (and the binary) exclude: refused at the entry, in
/// the statement form of main.ts and in a helper the bootstrap calls.
#[test]
fn an_excluded_path_with_a_trailing_slash_needs_core_12_6_1() {
    let message = |path: &str, shape: &str, core: &str, written: &str, fixed: &str| {
        format!(
            "error[NU0006]: the excluded path \"{path}\" {shape}: @nestjs/core {core}, before 12.6.1, matches it as written, \"{written}\", and so excludes other routes from the prefix than 12.6.1 and later, which match \"{fixed}\" and which nest-ultrafast reproduces: exclude \"{fixed}\", or update @nestjs/core to 12.6.1 or later"
        )
    };
    let cases = [
        (
            "'health/'",
            "health/",
            "ends with `/`",
            "/health/",
            "/health",
            "7:42",
        ),
        (
            "'plain', { path: 'ping//', method: RequestMethod.GET }",
            "ping//",
            "ends with `/`",
            "/ping//",
            "/ping",
            "7:51",
        ),
        ("'/', ''", "", "is empty", "", "/", "7:47"),
    ];
    for core in ["12.0.1", "12.5.0", "12.6.0"] {
        for (index, (exclude, path, shape, written, fixed, at)) in cases.iter().enumerate() {
            let (success, stderr) = prefix_app(
                &format!("floor-prefix-{core}-{index}"),
                core,
                &prefix_main(exclude),
            );
            assert!(!success, "{core} {exclude}: {stderr}");
            assert!(
                stderr.contains(&format!(
                    "{}\n  --> src/main.ts:{at}\n",
                    message(path, shape, core, written, fixed)
                )),
                "{core} {exclude}: {stderr}"
            );
            assert!(stderr.contains("(1 error)"), "{core} {exclude}: {stderr}");
        }
    }
    // From the fixing release on, and for paths without a trailing slash, nothing.
    for (index, (exclude, ..)) in cases.iter().enumerate() {
        let (success, stderr) = prefix_app(
            &format!("floor-prefix-12.6.1-{index}"),
            "12.6.1",
            &prefix_main(exclude),
        );
        assert!(success, "12.6.1 {exclude}: {stderr}");
    }
    let (success, stderr) = prefix_app(
        "floor-prefix-12.0.1-plain",
        "12.0.1",
        &prefix_main("'plain', '/', { path: 'ping', method: RequestMethod.GET }"),
    );
    assert!(success, "{stderr}");

    // Only the statement form reads webpack's hot-reload block: the refusal keeps that
    // form's reading, so it is the only error (as `difftest/apps/bootstrap` at the floor).
    let hot = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\ndeclare const module: any;\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  app.setGlobalPrefix('api', { exclude: ['health/'] });\n  await app.listen(3000);\n\n  if (module.hot) {\n    module.hot.accept();\n    module.hot.dispose(() => app.close());\n  }\n}\nvoid bootstrap();\n";
    let (success, stderr) = prefix_app("floor-prefix-hot-12.0.1", "12.0.1", hot);
    assert!(!success, "{stderr}");
    assert!(
        stderr.contains(&format!(
            "{}\n  --> src/main.ts:8:42\n",
            message("health/", "ends with `/`", "12.0.1", "/health/", "/health")
        )) && stderr.contains("(1 error)"),
        "{stderr}"
    );
    let (success, stderr) = prefix_app("floor-prefix-hot-12.6.1", "12.6.1", hot);
    assert!(success, "{stderr}");

    // The bootstrap as application code: `app` passed to a helper.
    let helper = "import { INestApplication } from '@nestjs/common';\nimport { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nfunction configure(app: INestApplication) {\n  app.setGlobalPrefix('api', { exclude: ['health/'] });\n}\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  configure(app);\n  await app.listen(3000);\n}\nbootstrap();\n";
    let (success, stderr) = prefix_app("floor-prefix-code-12.0.1", "12.0.1", helper);
    assert!(!success, "{stderr}");
    assert!(
        stderr.contains(&format!(
            "{}\n  --> src/main.ts:6:42\n",
            message("health/", "ends with `/`", "12.0.1", "/health/", "/health")
        )),
        "{stderr}"
    );
    let (success, stderr) = prefix_app("floor-prefix-code-12.6.1", "12.6.1", helper);
    assert!(success, "{stderr}");
}

const SWAGGER_TYPES: &str = "export declare function ApiSchema(options?: { name?: string; description?: string }): ClassDecorator;\nexport declare function ApiOkResponse(options?: object): MethodDecorator & ClassDecorator;\nexport declare function getSchemaPath(model: string | Function): string;\nexport declare function refs(...models: Function[]): { $ref: string }[];\n";
const SWAGGER_CONTROLLER: &str = "import { Controller, Get } from '@nestjs/common';\nimport { ApiOkResponse, ApiSchema, getSchemaPath, refs } from '@nestjs/swagger';\n\n@ApiSchema({ name: 'Kitty' })\nexport class Cat {}\n\n@ApiSchema()\nexport class Dog {}\n\n@ApiSchema({ description: 'no name' })\n@ApiSchema()\nexport class Fox {}\n\nexport class Plain {}\n\nconst Alias = Cat;\n\n@Controller('cats')\nexport class CatsController {\n  @Get('a')\n  @ApiOkResponse({ schema: { oneOf: [{ $ref: getSchemaPath(Cat) }, { $ref: getSchemaPath(Fox) }, { $ref: getSchemaPath(Plain) }, { $ref: getSchemaPath('Cat') }] } })\n  a() {\n    return 'a';\n  }\n\n  @Get('b')\n  @ApiOkResponse({ schema: { oneOf: refs(Cat, Dog, Plain) } })\n  b() {\n    return 'b';\n  }\n\n  @Get('c')\n  @ApiOkResponse({ schema: { $ref: getSchemaPath(Dog) } })\n  c() {\n    return 'c';\n  }\n\n  @Get('d')\n  @ApiOkResponse({ schema: { oneOf: refs(Cat, Alias) } })\n  d() {\n    return 'd';\n  }\n}\n";

/// Before @nestjs/swagger 12.1.3, `getSchemaPath(X)` throws when the class is defined if
/// X's first `@ApiSchema()` has no options, and `refs(x)` if `x` is null or undefined: a
/// decorator argument the build does not run. Under 12.1.2 only the calls known not to
/// throw are accepted; 12.1.3 accepts them all.
#[test]
fn schema_paths_that_throw_under_swagger_12_1_2_are_located() {
    let module = "import { Module } from '@nestjs/common';\nimport { CatsController } from './cats.controller';\n\n@Module({ controllers: [CatsController] })\nexport class AppModule {}\n";
    let main = include_str!("fixtures/unsupported-reqres/src/main.ts");
    let check = |version: &str| {
        let swagger = package_json("@nestjs/swagger", version);
        let app = scratch_app(
            &format!("floor-swagger-{version}"),
            &[
                ("tsconfig.json", TSCONFIG),
                ("src/main.ts", main),
                ("src/app.module.ts", module),
                ("src/cats.controller.ts", SWAGGER_CONTROLLER),
                ("node_modules/@nestjs/swagger/package.json", &swagger),
                ("node_modules/@nestjs/swagger/index.d.ts", SWAGGER_TYPES),
            ],
        );
        nest_ultrafast(&["check", "--app", app.to_str().unwrap()])
    };
    let (success, _, stderr) = check("12.1.2");
    assert!(!success, "{stderr}");
    let tail = "while 12.1.3 and later read `undefined` and go on";
    for (location, expected) in [
        (
            "src/cats.controller.ts:33:50",
            format!(
                "error[NU0010]: `getSchemaPath()` of @nestjs/swagger 12.1.2, before 12.1.3, may throw a TypeError when the class is defined, as it reads `.name` of the options of the class's first `@ApiSchema()`, which are not known here to be an object, {tail}: pass a class whose first `@ApiSchema()` takes an object literal (or a class without one, or a string), or update @nestjs/swagger to 12.1.3 or later"
            ),
        ),
        (
            "src/cats.controller.ts:39:47",
            format!(
                "error[NU0010]: `refs()` of @nestjs/swagger 12.1.2, before 12.1.3, may throw a TypeError when the class is defined, as it reads `.name` of each model, which is not known here to be a class, {tail}: pass classes by their names, or update @nestjs/swagger to 12.1.3 or later"
            ),
        ),
    ] {
        assert!(
            stderr.contains(&format!("{expected}\n  --> {location}\n")),
            "missing {expected} at {location} in:\n{stderr}"
        );
    }
    // `getSchemaPath()` of a named schema, of a class whose first `@ApiSchema()` has
    // options, of a class without one and of a string, and `refs()` of classes, pass.
    assert!(stderr.contains("(2 errors)"), "{stderr}");

    let (success, _, stderr) = check("12.1.3");
    assert!(success, "{stderr}");
}

/// The switches of the `releases` record (versions.mjs `MODELLED_IN`), in the IR's names,
/// with the runtime's field names.
const RELEASES: &[(&str, &str)] = &[
    ("prefixNotFound", "prefix_not_found"),
    ("excludedNotFound", "excluded_not_found"),
    ("builtinErrorCode", "builtin_error_code"),
    ("uuidV3Variant", "uuid_v3_variant"),
    ("uuidAll", "uuid_all"),
    ("consoleLogger1211", "console_logger_1211"),
    ("loggerArgs", "logger_args"),
    ("stripFalsyConstructor", "strip_falsy_constructor"),
    ("express53", "express_53"),
    ("propertyHierarchy", "property_hierarchy"),
    ("flushOnInitFailure", "flush_on_init_failure"),
    ("listenFlush", "listen_flush"),
    ("filterErrorCode", "filter_error_code"),
    ("jsonContentType", "json_content_type"),
    ("objectBodyWarning", "object_body_warning"),
    ("sseMessageCopy", "sse_message_copy"),
    ("sseErrorEvent", "sse_error_event"),
    ("schemaPathKeys", "schema_path_keys"),
    ("schemaMessagesCut", "schema_messages_cut"),
    ("schemaItemsInTurn", "schema_items_in_turn"),
    ("renderCopies", "render_copies"),
    ("toHtmlChecked", "to_html_checked"),
    ("viewSettingsChecked", "view_settings_checked"),
    ("closesOnShutdown", "closes_on_shutdown"),
];

/// The installed releases reach the runtime as the `releases` record: computed by the
/// frontend from `@nestjs/core` and the packages Nest loads from it (IR), lowered to the
/// LIR the engine reads at startup (left out when every switch is `true`), and written
/// into the native `main()`. `@nestjs/common` and `@nestjs/platform-express` are faked
/// inside `@nestjs/core`'s own `node_modules` (where Nest loads them from), so that the
/// application's types still come from the repository's.
#[test]
fn the_installed_releases_reach_the_runtime() {
    let app = |name: &str, main: &str, versions: [&str; 4]| {
        let [core, common, platform, express] = versions;
        let inner = "node_modules/@nestjs/core/node_modules";
        let mut files = [
            (
                "@nestjs/core",
                core,
                "node_modules/@nestjs/core/package.json".to_owned(),
            ),
            (
                "@nestjs/common",
                common,
                format!("{inner}/@nestjs/common/package.json"),
            ),
            (
                "@nestjs/platform-express",
                platform,
                format!("{inner}/@nestjs/platform-express/package.json"),
            ),
            ("express", express, format!("{inner}/express/package.json")),
        ]
        .map(|(name, version, path)| (path, package_json(name, version)));
        // The types of the faked `@nestjs/common` are the repository's (the version is
        // all that is faked), so that `NestFactory.create()` returns the real
        // `INestApplication`.
        let real = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../node_modules/@nestjs/common/index.d.ts")
            .canonicalize()
            .expect("npm install at the repository root");
        files[1].1 = format!(
            r#"{{ "name": "@nestjs/common", "version": "{common}", "types": {:?} }}"#,
            real.to_str().unwrap()
        );
        let mut all = vec![
            ("tsconfig.json", TSCONFIG),
            ("src/main.ts", main),
            ("src/app.module.ts", HEALTH_MODULE),
            ("node_modules/@nestjs/core/index.d.ts", CORE_TYPES),
        ];
        all.extend(
            files
                .iter()
                .map(|(path, text)| (path.as_str(), text.as_str())),
        );
        scratch_app(name, &all)
    };
    // (core, common, platform-express, express, the switches that are `false`)
    let installs: &[(&str, &str, &str, &str, &[&str])] = &[
        (
            "12.0.1",
            "12.0.0",
            "12.0.1",
            "5.2.1",
            // All but those of hbs and handlebars, which these installs do not have.
            &RELEASES
                .iter()
                .map(|(name, _)| *name)
                .filter(|name| !["toHtmlChecked", "viewSettingsChecked"].contains(name))
                .collect::<Vec<_>>(),
        ),
        // A mixed install (npm overrides): each switch follows its own package.
        (
            "12.4.1",
            "12.0.2",
            "12.1.2",
            "5.3.0",
            &[
                "excludedNotFound",
                "uuidAll",
                "consoleLogger1211",
                "loggerArgs",
                "stripFalsyConstructor",
                "objectBodyWarning",
                "schemaPathKeys",
                "schemaMessagesCut",
                "schemaItemsInTurn",
                "renderCopies",
                "closesOnShutdown",
            ],
        ),
        (
            "12.1.0",
            "12.6.3",
            "12.6.3",
            "5.3.0",
            &[
                "excludedNotFound",
                "propertyHierarchy",
                "flushOnInitFailure",
                "listenFlush",
                "sseMessageCopy",
                "sseErrorEvent",
                "schemaItemsInTurn",
                "closesOnShutdown",
            ],
        ),
        (
            "12.5.0",
            "12.5.0",
            "12.5.0",
            "5.3.0",
            &["schemaItemsInTurn", "closesOnShutdown"],
        ),
    ];
    // The statement form of main.ts, and the bootstrap as application code (`app` passed
    // to a helper): each computes the record.
    let statements = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nbootstrap();\n";
    let code = "import { INestApplication } from '@nestjs/common';\nimport { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nfunction configure(app: INestApplication) {\n  app.setGlobalPrefix('api');\n}\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  configure(app);\n  await app.listen(3000);\n}\nbootstrap();\n";
    for ((core, common, platform, express, off), (form, main)) in
        installs.iter().flat_map(|install| {
            [("statements", statements), ("code", code)].map(|form| (install, form))
        })
    {
        let dir = app(
            &format!("floor-releases-{core}-{common}-{platform}-{form}"),
            main,
            [core, common, platform, express],
        );
        let dir = dir.to_str().unwrap();
        // Engine: the IR (compact JSON), then the LIR (pretty).
        let (success, stdout, stderr) = nest_ultrafast(&["build", "--emit", "--app", dir]);
        assert!(success, "{core} {form}: {stderr}");
        for (name, _) in RELEASES {
            let fixed = !off.contains(name);
            assert!(
                stdout.contains(&format!("\"{name}\":{fixed}")),
                "{core} {form}: IR {name} {fixed}\n{stdout}"
            );
            // The LIR leaves the record out when every switch is `true`.
            let lir = format!("\"{name}\": {fixed}");
            assert_eq!(
                stdout.contains(&lir),
                !off.is_empty(),
                "{core} {form}: LIR {lir}\n{stdout}"
            );
        }
        // Native: `main()` sets the runtime's record first.
        let (success, stdout, stderr) =
            nest_ultrafast(&["build", "--native", "--emit", "--app", dir]);
        assert!(success, "{core} {form}: {stderr}");
        let fields: Vec<String> = RELEASES
            .iter()
            .map(|(name, field)| format!("{field}: {}", !off.contains(name)))
            .collect();
        let set = format!(
            "fn main() -> ExitCode {{\n    nest_ultrafast_runtime::releases::set(nest_ultrafast_runtime::releases::Releases {{ {}, }});\n",
            fields.join(", ")
        );
        assert!(stdout.contains(&set), "{core} {form}: {set}\n{stdout}");
    }
}
