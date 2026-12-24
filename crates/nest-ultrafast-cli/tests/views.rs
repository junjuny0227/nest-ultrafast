//! Server-side views (M22, frontend/lib/packages/hbs.mjs, `app.setBaseViewsDir()` and
//! `app.setViewEngine()` in bootstrap.mjs, `@Render()` in collect.mjs): the supported
//! forms check, and every form outside the subset is a located diagnostic with its exact
//! message, in the template itself for what a template has (the negative controls of
//! difftest/apps/views, views-production and sample-15-mvc).
//!
//! These need Node.js and `npm install` at the repository root (hbs 4.4.0).

use std::{path::PathBuf, process::Command};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const ENGINE: &str = "app.setBaseViewsDir('views');\n  app.setViewEngine('hbs');";
const INDEX: &str = "  @Get()\n  @Render('index')\n  index() {\n    return {};\n  }";

/// `src/main.ts` with these statements between `NestFactory.create()` and
/// `app.listen()` (from line 7, column 3).
fn main_ts(statements: &str) -> String {
    format!(
        "import {{ NestFactory }} from '@nestjs/core';\nimport {{ NestExpressApplication }} from '@nestjs/platform-express';\nimport {{ AppModule }} from './app.module';\n\nasync function bootstrap() {{\n  const app = await NestFactory.create<NestExpressApplication>(AppModule);\n  {statements}\n  await app.listen(3000);\n}}\nvoid bootstrap();\n"
    )
}

/// `src/app.module.ts` with these routes (from line 6).
fn module_ts(routes: &str) -> String {
    format!(
        "import {{ Controller, Get, Module, Render, Res }} from '@nestjs/common';\nimport type {{ Response }} from 'express';\n\n@Controller()\nexport class AppController {{\n{routes}\n}}\n\n@Module({{ controllers: [AppController] }})\nexport class AppModule {{}}\n"
    )
}

/// The diagnostics of `nest-ultrafast check` (`NUxxxx message`, `file:line:column`).
fn check(name: &str, files: &[(&str, &str)]) -> Vec<(String, String)> {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    for (path, text) in [&[("tsconfig.json", TSCONFIG)], files].concat() {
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
    if !found.is_empty() {
        let count = found.len();
        let summary = format!("({count} error{})", if count == 1 { "" } else { "s" });
        assert!(stderr.contains(&summary), "{summary}\n{stderr}");
    }
    found
}

/// Exactly these diagnostics, in this order.
fn refused(name: &str, files: &[(&str, &str)], expected: &[(&str, &str)]) {
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(message, at)| ((*message).to_owned(), (*at).to_owned()))
        .collect();
    assert_eq!(check(name, files), expected, "{name}");
}

/// Every supported form, a view that is not there (Nest answers its route with a 500, and
/// so does the binary) and a refused template no route names.
#[test]
fn supported_views_check() {
    let routes = "  @Get()\n  @Render('index')\n  index() {\n    return {};\n  }\n  @Get('b')\n  @Render('sub/page.hbs')\n  async b() {}\n  @Get('c')\n  @Render('missing')\n  c() {}";
    refused(
        "views-supported",
        &[
            (
                "src/main.ts",
                &main_ts("app.setBaseViewsDir(['views', 'more']);\n  app.setViewEngine('hbs');"),
            ),
            ("src/app.module.ts", &module_ts(routes)),
            (
                "views/index.hbs",
                "{{! c }}{{#if x}}{{~y}}{{else if z}}{{{w}}}{{else}}{{&v}}{{/if}}{{#each l}}{{@index}} {{../q}} {{this}}{{/each}}",
            ),
            ("more/sub/page/index.hbs", "{{#unless a}}\\{{b}}{{/unless}}"),
            ("views/layout.hbs", "{{{body}}}"),
            ("views/unused.hbs", "{{> partial}}"),
        ],
        &[],
    );
}

#[test]
fn templates_outside_the_subset_are_refused_in_the_template() {
    // (view, its text, message, line:column)
    let views = [
        (
            "partial",
            "<b>\n  {{> header}}",
            "not supported in a view yet: a partial (`{{> header}}`)",
            "2:3",
        ),
        (
            "block-partial",
            "{{#> layout}}x{{/layout}}",
            "not supported in a view yet: a partial block (`{{#> layout}}`)",
            "1:1",
        ),
        (
            "helper",
            "a {{format price}}",
            "not supported in a view yet: a call of the helper `format` with arguments",
            "1:3",
        ),
        (
            "bare-helper",
            "{{log}}",
            "not supported in a view yet: a call of the helper `log`",
            "1:1",
        ),
        (
            "hash",
            "{{link href=\"x\"}}",
            "not supported in a view yet: a call of the helper `link` with arguments",
            "1:1",
        ),
        (
            "with",
            "\n{{#with user}}{{name}}{{/with}}",
            "not supported in a view yet: a block of `with` (only `if`, `unless` and `each` are supported)",
            "2:1",
        ),
        (
            "section",
            "{{#items}}{{/items}}",
            "not supported in a view yet: a block of `items` (only `if`, `unless` and `each` are supported)",
            "1:1",
        ),
        (
            "inverse",
            "{{^items}}none{{/items}}",
            "not supported in a view yet: an inverse block (`{{^items}}`)",
            "1:1",
        ),
        (
            "literal",
            "{{\"a b\"}}",
            "not supported in a view yet: the literal `\"a b\"`",
            "1:3",
        ),
        (
            "number",
            "{{#if 1}}{{/if}}",
            "not supported in a view yet: the literal `1`",
            "1:7",
        ),
        (
            "sub",
            "{{#if (eq a b)}}{{/if}}",
            "not supported in a view yet: a subexpression (`(helper ...)`)",
            "1:7",
        ),
        (
            "raw",
            "{{{{raw}}}}{{x}}{{{{/raw}}}}",
            "not supported in a view yet: a raw block (`{{{{raw}}}}`)",
            "1:1",
        ),
        (
            "decorator",
            "{{* activate}}",
            "not supported in a view yet: a decorator (`{{* activate}}`)",
            "1:1",
        ),
        (
            "params",
            "{{#each items as |item|}}{{/each}}",
            "not supported in a view yet: block parameters (`as |name|`)",
            "1:1",
        ),
        (
            "root",
            "{{@root.title}}",
            "not supported in a view yet: `@root.title` (only `@index`, `@key`, `@first` and `@last` are supported)",
            "1:3",
        ),
        (
            "proto",
            "{{user.constructor}}",
            "not supported in a view yet: `constructor`, which every object inherits",
            "1:3",
        ),
        (
            "escape",
            "{{[a\\]b]}}",
            "not supported in a view yet: a path segment with an escape or a line break",
            "1:3",
        ),
        (
            "syntax",
            "ok\n{{#if a}}\nopen",
            "Handlebars cannot parse this view: Expecting 'OPEN_INVERSE_CHAIN', 'INVERSE', 'OPEN_ENDBLOCK', got 'EOF'",
            "3:1",
        ),
        (
            "two",
            "{{#if a b}}{{/if}}",
            "not supported in a view yet: `{{#if}}` with more than one argument",
            "1:1",
        ),
    ];
    let routes: Vec<String> = views
        .iter()
        .enumerate()
        .map(|(i, (view, ..))| format!("  @Get('{view}')\n  @Render('{view}')\n  r{i}() {{}}"))
        .collect();
    let paths: Vec<String> = views.iter().map(|v| format!("views/{}.hbs", v.0)).collect();
    let (main, module) = (main_ts(ENGINE), module_ts(&routes.join("\n")));
    let mut files = vec![
        ("src/main.ts", main.as_str()),
        ("src/app.module.ts", module.as_str()),
        // The layout every view gets.
        ("views/layout.hbs", "a\r\n {{> nav}}"),
    ];
    files.extend(
        paths
            .iter()
            .zip(&views)
            .map(|(path, view)| (path.as_str(), view.1)),
    );
    let mut expected = vec![(
        "NU0010 not supported in a view yet: a partial (`{{> nav}}`)".to_owned(),
        "views/layout.hbs:2:2".to_owned(),
    )];
    expected.extend(
        views.iter().zip(&paths).map(|((_, _, message, at), path)| {
            (format!("NU0010 {message}"), format!("{path}:{at}"))
        }),
    );
    assert_eq!(check("views-templates", &files), expected);
}

#[test]
fn bootstrap_forms_outside_the_subset_are_refused() {
    // (statements, message, line:column of src/main.ts)
    let cases = [
        (
            "app.setViewEngine('ejs');",
            "`app.setViewEngine()` takes 'hbs' here: the view engine `ejs` is not supported",
            "7:21",
        ),
        (
            "app.setViewEngine(process.env.ENGINE ?? 'hbs');",
            "`app.setViewEngine()` takes 'hbs' here (known when the application is built)",
            "7:21",
        ),
        (
            "app.setBaseViewsDir(process.env.VIEWS ?? 'views');\n  app.setViewEngine('hbs');",
            "the path of `app.setBaseViewsDir()`: `process.env.VIEWS ?? 'views'` is not a literal (it must be known when the application is built)",
            "7:23",
        ),
        (
            "app.setBaseViewsDir([]);\n  app.setViewEngine('hbs');",
            "the path of `app.setBaseViewsDir()` must be a non-empty string or path, or an array of them, here",
            "7:23",
        ),
        (
            "app.engine('html', () => undefined);\n  app.setViewEngine('hbs');",
            "`app.engine()`: registering a view engine is not supported (`app.setViewEngine('hbs')` is)",
            "7:3",
        ),
        (
            "app.set('views', 'views');\n  app.setViewEngine('hbs');",
            "the Express setting 'views' is not reproduced: the views directory is set with `app.setBaseViewsDir()` here",
            "7:11",
        ),
        (
            "app.enable('view cache');\n  app.setViewEngine('hbs');",
            "the Express setting 'view cache' is not reproduced: views are kept as Express keeps them by default: only under `NODE_ENV=production`",
            "7:14",
        ),
    ];
    for (i, (statements, message, at)) in cases.iter().enumerate() {
        refused(
            &format!("views-bootstrap-{i}"),
            &[
                ("src/main.ts", &main_ts(statements)),
                ("src/app.module.ts", &module_ts(INDEX)),
                ("views/index.hbs", "x"),
            ],
            &[(&format!("NU0006 {message}"), &format!("src/main.ts:{at}"))],
        );
    }
}

#[test]
fn render_forms_outside_the_subset_are_refused() {
    refused(
        "views-no-engine",
        &[
            ("src/main.ts", &main_ts("app.setBaseViewsDir('views');")),
            ("src/app.module.ts", &module_ts(INDEX)),
        ],
        &[(
            "NU0001 `@Render('index')` without `app.setViewEngine('hbs')` in the bootstrap is not supported: the view has no extension, and Express no default engine to take one from (Node answers its route with a 500)",
            "src/app.module.ts:7:11",
        )],
    );
    // Express loads the engine an extension names; what the view has is checked as ever.
    let page = INDEX.replace("'index'", "'page.hbs'");
    for (name, statements, dir) in [
        (
            "views-extension",
            "app.setBaseViewsDir(['pages']);",
            "pages",
        ),
        ("views-extension-default", "", "views"),
    ] {
        let main = main_ts(statements);
        let module = module_ts(&page);
        let view = format!("{dir}/page.hbs");
        let files = |text| {
            [
                ("src/main.ts", main.as_str()),
                ("src/app.module.ts", module.as_str()),
                (view.as_str(), text),
            ]
        };
        refused(name, &files("{{title}}"), &[]);
        refused(
            name,
            &files("{{> nav}}"),
            &[(
                "NU0010 not supported in a view yet: a partial (`{{> nav}}`)",
                &format!("{view}:1:1"),
            )],
        );
    }
    let routes = "  @Get('a')\n  @Render('')\n  a() {}\n  @Get('b')\n  @Render('page.ejs')\n  b() {}\n  @Get('c')\n  @Render('index')\n  c(@Res() res: Response) {\n    res.send('x');\n  }";
    refused(
        "views-render-forms",
        &[
            ("src/main.ts", &main_ts(ENGINE)),
            ("src/app.module.ts", &module_ts(routes)),
        ],
        &[
            (
                "NU0001 `@Render()` takes the name of a view here, a non-empty string literal",
                "src/app.module.ts:7:11",
            ),
            (
                "NU0001 `@Render('page.ejs')`: Express takes the extension `.ejs` for the name of another view engine, and only hbs is supported",
                "src/app.module.ts:10:11",
            ),
            (
                "NU0001 `@Render()` on a route with `@Res()` is not supported yet",
                "src/app.module.ts:13:11",
            ),
        ],
    );
}
