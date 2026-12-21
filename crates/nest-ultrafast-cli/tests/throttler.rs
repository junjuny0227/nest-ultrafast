//! @nestjs/throttler (frontend/lib/packages/throttler.mjs): the forms nest-ultrafast does
//! not reproduce are located diagnostics (the negative controls of
//! difftest/apps/throttler, throttler-named and throttler-guard).
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript, the
//! `@nestjs/*` type declarations and @nestjs/throttler).

use std::{
    path::{Path, PathBuf},
    process::Command,
};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";
const IMPORTS: &str = "import { Controller, ExecutionContext, Get, Injectable, Module, UseGuards } from '@nestjs/common';\nimport { APP_GUARD } from '@nestjs/core';\nimport { InjectThrottlerStorage, SkipThrottle, Throttle, ThrottlerGuard, ThrottlerModule, ThrottlerStorage, seconds } from '@nestjs/throttler';\n";

/// `nest-ultrafast check` of an app whose `app.module.ts` is [`IMPORTS`] then `body`,
/// with @nestjs/throttler at `version` (a copy of the repository's with that version)
/// or the repository's: success and stderr.
fn check(name: &str, body: &str, version: Option<&str>) -> (bool, String) {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    for (path, text) in [
        ("tsconfig.json", TSCONFIG.to_owned()),
        ("src/main.ts", MAIN.to_owned()),
        ("src/app.module.ts", format!("{IMPORTS}{body}")),
    ] {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    if let Some(version) = version {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../node_modules");
        let to = app.join("node_modules/@nestjs/throttler");
        copy_dir(&root.join("@nestjs/throttler"), &to);
        let manifest = to.join("package.json");
        let text = std::fs::read_to_string(&manifest).unwrap();
        let start = text.find("\"version\": \"").unwrap() + "\"version\": \"".len();
        let end = start + text[start..].find('"').unwrap();
        std::fs::write(
            &manifest,
            format!("{}{version}{}", &text[..start], &text[end..]),
        )
        .unwrap();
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

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &to.join(entry.file_name()));
        } else {
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

/// A module with `imports` and `providers`, and a controller of one route.
fn app(imports: &str, providers: &str, before: &str, route: &str) -> String {
    format!(
        "{before}\n@Controller()\nexport class AppController {{\n{route}  @Get()\n  get() {{\n    return 'ok';\n  }}\n}}\n\n@Module({{ imports: [{imports}], controllers: [AppController], providers: [{providers}] }})\nexport class AppModule {{}}\n"
    )
}

const ROOT: &str = "ThrottlerModule.forRoot([{ ttl: 60000, limit: 3 }])";
const GLOBAL: &str = "{ provide: APP_GUARD, useClass: ThrottlerGuard }";

/// Each diagnostic: the message it contains and where (`src/app.module.ts:line:column`).
fn refused(name: &str, body: &str, version: Option<&str>, expected: &[(&str, &str)]) {
    let (ok, stderr) = check(name, body, version);
    assert!(!ok, "{name} was accepted:\n{stderr}");
    for (message, at) in expected {
        let found = stderr.lines().enumerate().any(|(i, line)| {
            line.contains(message)
                && stderr
                    .lines()
                    .nth(i + 1)
                    .is_some_and(|next| next.contains(&format!("src/app.module.ts:{at}")))
        });
        assert!(found, "{name}: no `{message}` at {at}:\n{stderr}");
    }
}

#[test]
fn the_supported_forms_check() {
    let body = app(
        ROOT,
        GLOBAL,
        "",
        "  @Throttle({ default: { limit: 1, ttl: seconds(10) } })\n  @SkipThrottle({ other: true })\n",
    );
    let (ok, stderr) = check("throttler-supported", &body, None);
    assert!(ok, "{stderr}");
    assert!(stderr.contains("packages: @nestjs/throttler)"), "{stderr}");
}

#[test]
fn storages_other_than_the_in_memory_one_are_refused() {
    refused(
        "throttler-storage",
        &app(
            "ThrottlerModule.forRoot({ throttlers: [{ ttl: 60000, limit: 3 }], storage: redis })",
            GLOBAL,
            "const redis = {} as ThrottlerStorage;",
            "",
        ),
        None,
        &[("`storage` replaces ThrottlerModule's in-memory", "13:")],
    );
    refused(
        "throttler-inject-storage",
        &app(
            ROOT,
            "Counter",
            "@Injectable()\nexport class Counter {\n  constructor(@InjectThrottlerStorage() private readonly storage: ThrottlerStorage) {}\n}",
            "",
        ),
        None,
        &[("`@InjectThrottlerStorage()` is not supported", "6:15")],
    );
}

#[test]
fn functions_in_the_options_are_refused() {
    refused(
        "throttler-option-functions",
        &app(
            "ThrottlerModule.forRoot({ throttlers: [{ ttl: 60000, limit: 3, getTracker: (req) => req.ip }], skipIf: () => false, errorMessage: () => 'no', generateKey: (c, s) => s, ignoreUserAgents: [/bot/] })",
            GLOBAL,
            "",
            "",
        ),
        None,
        &[
            ("`getTracker` in the options is not supported yet", "13:84"),
            ("`skipIf` is not supported yet", "13:116"),
            (
                "`errorMessage` as a function is not supported yet",
                "13:137",
            ),
            (
                "`generateKey` in the options is not supported yet",
                "13:163",
            ),
            ("`ignoreUserAgents` is not supported yet", "13:189"),
        ],
    );
    refused(
        "throttler-async-use-class",
        &app(
            "ThrottlerModule.forRootAsync({ useClass: Options })",
            GLOBAL,
            "class Options {\n  createThrottlerOptions() {\n    return [{ ttl: 1000, limit: 1 }];\n  }\n}",
            "",
        ),
        None,
        &[("`useClass` is not supported yet", "17:")],
    );
    refused(
        "throttler-async-storage",
        &app(
            "ThrottlerModule.forRootAsync({ useFactory: () => ({ throttlers: [{ ttl: 1000, limit: 1 }], storage: {} as ThrottlerStorage }) })",
            GLOBAL,
            "",
            "",
        ),
        None,
        &[("`storage` replaces ThrottlerModule's in-memory", "13:")],
    );
    refused(
        "throttler-empty",
        &app("ThrottlerModule.forRoot([])", GLOBAL, "", ""),
        None,
        &[(
            "an empty throttler list in `ThrottlerModule.forRoot()`",
            "13:",
        )],
    );
}

#[test]
fn throttle_values_must_be_constant() {
    refused(
        "throttler-throttle-tracker",
        &app(
            ROOT,
            GLOBAL,
            "",
            "  @Throttle({ default: { limit: 1, ttl: 1000, getTracker: () => 'x' } })\n",
        ),
        None,
        &[("`getTracker` in `@Throttle()` is not supported yet", "7:47")],
    );
    refused(
        "throttler-throttle-env",
        &app(
            ROOT,
            GLOBAL,
            "",
            "  @Throttle({ default: { limit: Number(process.env.LIMIT), ttl: 1000 } })\n",
        ),
        None,
        &[("the options of `@Throttle()`", "7:")],
    );
}

#[test]
fn guard_members_the_package_calls_itself_cannot_be_replaced() {
    refused(
        "throttler-guard-members",
        &app(
            ROOT,
            "{ provide: APP_GUARD, useClass: AppGuard }",
            "@Injectable()\nexport class AppGuard extends ThrottlerGuard {\n  getRequestResponse(context: ExecutionContext) {\n    return { req: {}, res: {} } as any;\n  }\n}",
            "",
        ),
        None,
        &[(
            "`getRequestResponse` of `ThrottlerGuard` cannot be replaced here",
            "6:3",
        )],
    );
    refused(
        "throttler-guard-new",
        &app(
            ROOT,
            "",
            "",
            "  @UseGuards(new ThrottlerGuard({} as any, {} as any, {} as any))\n",
        ),
        None,
        &[("`ThrottlerGuard` is supported by class only", "7:")],
    );
}

#[test]
fn numbers_that_answer_differently_below_6_7_1_are_refused_naming_both_versions() {
    let body = app(
        ROOT,
        GLOBAL,
        "",
        "  @Throttle({ default: { limit: 0, ttl: 1000 } })\n",
    );
    refused(
        "throttler-6-6-0-numbers",
        &body,
        Some("6.6.0"),
        &[("@nestjs/throttler 6.6.0, before 6.7.1, falls back", "7:13")],
    );
    let (ok, stderr) = check("throttler-6-7-1-numbers", &body, Some("6.7.1"));
    assert!(ok, "{stderr}");
    let (ok, stderr) = check("throttler-6-5-0", &app(ROOT, GLOBAL, "", ""), Some("6.5.0"));
    assert!(!ok && stderr.contains(">=6.6.0 <7.0.0"), "{stderr}");
}
