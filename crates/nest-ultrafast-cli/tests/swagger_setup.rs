//! `SwaggerModule.setup()` served as the build computed it (frontend/lib/bootstrap.mjs
//! `swaggerReader`, frontend/lib/swagger-capture.mjs): the forms whose answers the build
//! cannot compute are located NU0006s (the negative controls of difftest/apps/swagger-setup),
//! and @nestjs/swagger's compiler plugin stays a NU0010 with the swc builder.
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript,
//! @nestjs/swagger and the `@nestjs/*` type declarations).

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

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const APP_MODULE: &str = "import { Controller, Get, Module } from '@nestjs/common';\n\n@Controller('health')\nexport class HealthController {\n  @Get()\n  check() {\n    return 'ok';\n  }\n}\n\n@Module({ controllers: [HealthController] })\nexport class AppModule {}\n";

/// `nest-ultrafast check` of an app whose bootstrap runs `body` after
/// `const app = await NestFactory.create(AppModule);`: its stderr.
fn check(name: &str, body: &str, nest_cli: Option<&str>) -> (bool, String) {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    let main = format!(
        "import {{ NestFactory }} from '@nestjs/core';\nimport {{ DocumentBuilder, SwaggerModule }} from '@nestjs/swagger';\nimport {{ AppModule }} from './app.module';\n\nasync function bootstrap() {{\n  const app = await NestFactory.create(AppModule);\n{body}  await app.listen(3000);\n}}\nvoid bootstrap();\n"
    );
    let mut files = vec![
        ("tsconfig.json", TSCONFIG.to_owned()),
        ("src/main.ts", main),
        ("src/app.module.ts", APP_MODULE.to_owned()),
    ];
    if let Some(nest_cli) = nest_cli {
        files.push(("nest-cli.json", nest_cli.to_owned()));
    }
    for (path, text) in files {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let (success, _, stderr) = nest_ultrafast(&["check", "--app", app.to_str().unwrap()]);
    (success, stderr)
}

fn assert_refused(name: &str, body: &str, location: &str, message: &str) {
    let (success, stderr) = check(name, body, None);
    assert!(!success, "{name}: {stderr}");
    assert!(
        stderr.contains(&format!("error[NU0006]: {message}\n  --> {location}\n")),
        "{name}: missing {message} at {location} in:\n{stderr}"
    );
}

const CONFIG: &str = "  const config = new DocumentBuilder().setTitle('Cats').build();\n";

#[test]
fn constant_setup_is_accepted() {
    let (success, stderr) = check(
        "swagger-setup-accepted",
        &format!(
            "{CONFIG}  const document = SwaggerModule.createDocument(app, config);\n  SwaggerModule.setup('docs', app, document, {{ jsonDocumentUrl: 'docs/openapi.json' }});\n  if (process.env.DOCS) {{\n    SwaggerModule.setup('more', app, () => SwaggerModule.createDocument(app, config));\n  }}\n"
        ),
        None,
    );
    assert!(success, "{stderr}");
}

#[test]
fn a_document_from_the_environment_is_refused() {
    assert_refused(
        "swagger-setup-env-title",
        "  const config = new DocumentBuilder().setTitle(process.env.TITLE ?? 'Cats').build();\n  SwaggerModule.setup('docs', app, SwaggerModule.createDocument(app, config));\n",
        "src/main.ts:7:49",
        "the arguments of `DocumentBuilder.setTitle()` must be known when the application is built (the document is computed then): `process.env.TITLE ?? 'Cats'` is not a literal",
    );
}

#[test]
fn changing_the_document_is_refused() {
    assert_refused(
        "swagger-setup-post-process",
        &format!(
            "{CONFIG}  const document = SwaggerModule.createDocument(app, config);\n  document.info.title = 'Dogs';\n  SwaggerModule.setup('docs', app, document);\n"
        ),
        "src/main.ts:9:3",
        "the OpenAPI document `SwaggerModule.createDocument()` returns is computed when the application is built: the application's code may only pass it to `SwaggerModule.setup()` here (reading or changing it is not supported)",
    );
}

#[test]
fn a_builder_in_a_variable_is_refused() {
    assert_refused(
        "swagger-setup-builder-variable",
        "  const builder = new DocumentBuilder();\n  builder.setTitle('Cats');\n  SwaggerModule.setup('docs', app, SwaggerModule.createDocument(app, builder.build()));\n",
        "src/main.ts:7:19",
        "a `DocumentBuilder` is supported as one chain `new DocumentBuilder()....build()` here, not kept in a variable",
    );
}

#[test]
fn a_non_constant_builder_argument_is_refused() {
    assert_refused(
        "swagger-setup-dynamic-version",
        "  const version = String(Date.now());\n  const config = new DocumentBuilder().setTitle('Cats').setVersion(version).build();\n  SwaggerModule.setup('docs', app, SwaggerModule.createDocument(app, config));\n",
        "src/main.ts:8:68",
        "the arguments of `DocumentBuilder.setVersion()` must be known when the application is built (the document is computed then): `version` is not a literal",
    );
}

#[test]
fn a_function_option_is_refused() {
    assert_refused(
        "swagger-setup-patch-document",
        &format!(
            "{CONFIG}  SwaggerModule.setup('docs', app, SwaggerModule.createDocument(app, config), {{ patchDocumentOnRequest: (req, res, document) => document }});\n"
        ),
        "src/main.ts:8:105",
        "the options of `SwaggerModule.setup()`: a function is not supported here (nest-ultrafast does not carry the application's functions into the build-time run of @nestjs/swagger yet)",
    );
}

#[test]
fn a_route_parameter_in_the_path_is_refused() {
    assert_refused(
        "swagger-setup-param-path",
        &format!(
            "{CONFIG}  SwaggerModule.setup(':version/docs', app, SwaggerModule.createDocument(app, config));\n"
        ),
        "src/main.ts:8:23",
        "the path of `SwaggerModule.setup()` must be a plain path known when the application is built here (letters, digits, `-`, `.`, `_`, `~` and `/` between segments; no route parameters)",
    );
}

#[test]
fn a_custom_swagger_ui_path_is_refused() {
    assert_refused(
        "swagger-setup-custom-ui",
        &format!(
            "{CONFIG}  SwaggerModule.setup('docs', app, SwaggerModule.createDocument(app, config), {{ customSwaggerUiPath: './ui' }});\n"
        ),
        "src/main.ts:8:79",
        "`customSwaggerUiPath` of `SwaggerModule.setup()` is not supported yet: it serves Swagger UI from another directory",
    );
}

/// What `setup()` registers after `app.listen()` sits behind Nest's router and 404 handler
/// in Express; the build refuses a call it sees running after one: later in the same
/// block, in the callback of `app.listen()`, or in a function called after it.
#[test]
fn setup_after_listen_is_refused() {
    const SETUP: &str =
        "SwaggerModule.setup('docs', app, SwaggerModule.createDocument(app, config));";
    let message = |listen: &str| {
        format!(
            "`SwaggerModule.setup()` after `app.listen()` ({listen}) is not supported: Nest has mounted its router and its 404 handler by then, so Express would put what `setup()` registers after them; call it before `app.listen()`"
        )
    };
    assert_refused(
        "swagger-setup-after-listen",
        &format!("{CONFIG}  await app.listen(3001);\n  {SETUP}\n"),
        "src/main.ts:9:3",
        &message("src/main.ts:8:9"),
    );
    assert_refused(
        "swagger-setup-listen-callback",
        &format!("{CONFIG}  await app.listen(3001, () => {{\n    {SETUP}\n  }});\n"),
        "src/main.ts:9:5",
        &message("src/main.ts:8:9"),
    );
    assert_refused(
        "swagger-setup-helper-after-listen",
        &format!(
            "{CONFIG}  const docs = () => {{\n    {SETUP}\n  }};\n  await app.listen(3001);\n  docs();\n"
        ),
        "src/main.ts:9:5",
        &message("src/main.ts:11:9"),
    );
    // The same helper called before `app.listen()` is accepted.
    let (success, stderr) = check(
        "swagger-setup-helper-before-listen",
        &format!("{CONFIG}  const docs = () => {{\n    {SETUP}\n  }};\n  docs();\n"),
        None,
    );
    assert!(success, "{stderr}");
}

/// The swc builder emits other JavaScript than the build-time run's (tsc's), and the
/// webpack builder bundles it: `setup()` is refused there, and so is the plugin with webpack.
#[test]
fn other_builders_are_refused() {
    let (success, stderr) = check(
        "swagger-setup-swc",
        &format!(
            "{CONFIG}  SwaggerModule.setup('docs', app, SwaggerModule.createDocument(app, config));\n"
        ),
        Some(r#"{ "compilerOptions": { "builder": "swc" } }"#),
    );
    assert!(!success, "{stderr}");
    assert!(
        stderr.contains("error[NU0006]: what `SwaggerModule.setup()` serves cannot be computed: the swc builder of nest-cli.json: nest-ultrafast computes what `SwaggerModule.setup()` serves from the JavaScript the tsc builder emits\n  --> src/main.ts:8:3\n"),
        "{stderr}"
    );
    let (success, stderr) = check(
        "swagger-setup-webpack-plugin",
        "",
        Some(r#"{ "compilerOptions": { "webpack": true, "plugins": ["@nestjs/swagger"] } }"#),
    );
    assert!(!success, "{stderr}");
    assert!(
        stderr.contains("error[NU0010]: the compiler plugin of @nestjs/swagger is not supported with the webpack builder: "),
        "{stderr}"
    );
}
