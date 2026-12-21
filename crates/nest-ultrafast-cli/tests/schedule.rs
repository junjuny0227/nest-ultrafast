//! @nestjs/schedule (frontend/lib/packages/schedule.mjs, translate packages/schedule.rs):
//! the forms nest-ultrafast does not reproduce are located diagnostics (the negative
//! controls of difftest/apps/schedule, schedule-jobs, schedule-shutdown and
//! sample-27-scheduling).
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript, the
//! `@nestjs/*` type declarations, @nestjs/schedule and cron).

use std::{
    path::{Path, PathBuf},
    process::Command,
};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";
const IMPORTS: &str = "import { Injectable, Module } from '@nestjs/common';\nimport { Cron, CronExpression, Interval, ScheduleModule, SchedulerRegistry, Timeout } from '@nestjs/schedule';\n";

/// `nest-ultrafast check` of an app whose `app.module.ts` is [`IMPORTS`] then `body`,
/// with @nestjs/schedule at `version` (a copy of the repository's with that version) or
/// the repository's: success and stderr.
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
        let to = app.join("node_modules/@nestjs/schedule");
        copy_dir(&root.join("@nestjs/schedule"), &to);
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

/// `class` then a module that imports `imports` and provides `providers`.
fn app(class: &str, providers: &str, imports: &str) -> String {
    format!(
        "{class}\n@Module({{ imports: [{imports}], providers: [{providers}] }})\nexport class AppModule {{}}\n"
    )
}

const ROOT: &str = "ScheduleModule.forRoot()";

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
        "const EVERY = '*/5 * * * * *';\n@Injectable()\nexport class Jobs {\n  constructor(private readonly registry: SchedulerRegistry) {}\n\n  @Cron(EVERY, { name: 'a', timeZone: 'America/Sao_Paulo', waitForCompletion: true })\n  a() {}\n\n  @Interval('i', 60 * 1000)\n  b() {}\n\n  @Timeout(`${'t'}1`, 5)\n  c() {}\n\n  @Cron(CronExpression.EVERY_DAY_AT_MIDNIGHT, { utcOffset: -90, initialDelay: 10, threshold: 0 })\n  d() {}\n\n  async stop() {\n    await this.registry.getCronJob('a').stop();\n    return this.registry.doesExist('cron', 'a');\n  }\n}\n",
        "Jobs",
        ROOT,
    );
    let (ok, stderr) = check("schedule-supported", &body, None);
    assert!(ok, "{stderr}");
    assert!(stderr.contains("packages: @nestjs/schedule)"), "{stderr}");
}

#[test]
fn what_cron_rejects_when_nest_mounts_the_job_is_refused_with_its_message() {
    refused(
        "schedule-cron-errors",
        &app(
            "@Injectable()\nexport class Jobs {\n  @Cron('61 * * * * *')\n  a() {}\n\n  @Cron('* * * * *', { timeZone: 'Mars/Olympus' })\n  b() {}\n\n  @Cron('0 0 0 30 2 *')\n  c() {}\n\n  @Cron('* * * * * *', { timeZone: 'UTC', utcOffset: 60 } as any)\n  d() {}\n\n  @Cron('* * * * * *', { utcOffset: 100000 })\n  e() {}\n}\n",
            "Jobs",
            ROOT,
        ),
        None,
        &[
            ("CronError: Field value (61) is out of range", "5:9"),
            ("CronError: Invalid timezone.", "8:9"),
            ("No execution date was found in the next 8 years.", "11:9"),
            ("with both `timeZone` and `utcOffset`", "14:24"),
            ("ERROR: You specified an invalid UTC offset.", "17:9"),
        ],
    );
}

#[test]
fn duplicate_names_values_and_options_are_refused() {
    refused(
        "schedule-names",
        &app(
            "@Injectable()\nexport class Jobs {\n  @Cron(CronExpression.EVERY_MINUTE, { name: 'x' })\n  a() {}\n\n  @Cron('* * * * *', { name: 'x' })\n  b() {}\n\n  @Interval('x', 10)\n  c() {}\n\n  @Timeout('t', 10)\n  d() {}\n\n  @Timeout('t', 20)\n  e() {}\n}\n",
            "Jobs",
            ROOT,
        ),
        None,
        &[
            (
                "a second Cron Job named `x` (the first is at app.module.ts:5)",
                "8:3",
            ),
            (
                "`Error: Timeout with the given name (t) already exists. Ignored.`",
                "17:3",
            ),
        ],
    );
    refused(
        "schedule-values",
        &app(
            "@Injectable()\nexport class Jobs {\n  @Interval(-5)\n  a() {}\n\n  @Timeout(1.5)\n  b() {}\n\n  @Cron('* * * * *', { runOnInit: true } as any)\n  c() {}\n\n  @Cron(new Date())\n  d() {}\n\n  @Timeout(10)\n  @Interval(10)\n  e() {}\n}\n",
            "Jobs",
            ROOT,
        ),
        None,
        &[
            ("`@Interval()` takes a whole number of milliseconds", "5:13"),
            ("`@Timeout()` takes a whole number of milliseconds", "8:12"),
            ("`runOnInit` is not an option of `@Cron()`", "11:24"),
            (
                "the expression of `@Cron()`: `new Date()` is not a literal",
                "14:9",
            ),
            (
                "more than one of `@Cron()`, `@Interval()` and `@Timeout()`",
                "18:3",
            ),
        ],
    );
    refused(
        "schedule-options",
        &app(
            "@Injectable()\nexport class Jobs {}\n",
            "Jobs",
            "ScheduleModule.forRoot({ cronJobs: false, other: 1 } as any)",
        ),
        None,
        &[(
            "`other` is not an option of `ScheduleModule.forRoot()`",
            "6:63",
        )],
    );
    refused(
        "schedule-async",
        &app(
            "@Injectable()\nexport class Jobs {}\n",
            "Jobs",
            "ScheduleModule.forRootAsync({ useFactory: () => ({}) })",
        ),
        None,
        &[(
            "`ScheduleModule.forRootAsync()` of @nestjs/schedule is not supported yet",
            "6:21",
        )],
    );
}

#[test]
fn jobs_made_at_run_time_and_cron_s_objects_are_refused() {
    refused(
        "schedule-dynamic",
        &format!(
            "import {{ CronJob }} from 'cron';\n{}",
            app(
                "@Injectable()\nexport class Jobs {\n  constructor(private readonly registry: SchedulerRegistry) {}\n\n  add() {\n    this.registry.addCronJob('x', CronJob.from({ cronTime: '* * * * *', onTick: () => {} }));\n  }\n\n  next() {\n    return this.registry.getCronJob('x').nextDate();\n  }\n\n  timer() {\n    return this.registry.getInterval('x');\n  }\n}\n",
                "Jobs",
                ROOT,
            )
        ),
        None,
        &[
            ("importing `cron` (`CronJob`) is not supported yet", "3:25"),
            (
                "`addCronJob()` of `SchedulerRegistry` (@nestjs/schedule)",
                "9:19",
            ),
            ("`nextDate()` of `CronJob` (@nestjs/schedule)", "13:42"),
            (
                "`getInterval()` of `SchedulerRegistry` (@nestjs/schedule)",
                "17:26",
            ),
        ],
    );
}

#[test]
fn forms_that_answer_differently_before_a_fix_are_refused_naming_both_versions() {
    let body = app(
        "@Injectable()\nexport class Jobs {\n  @Cron('* * * * *', { name: 'a', waitForCompletion: true })\n  a() {}\n\n  @Cron('* * * * *', { name: 'b', initialDelay: 1000 })\n  b() {}\n}\n",
        "Jobs",
        ROOT,
    );
    refused(
        "schedule-12-0-1",
        &body,
        Some("12.0.1"),
        &[
            (
                "`waitForCompletion`: @nestjs/schedule 12.0.1, before 12.0.3,",
                "5:54",
            ),
            (
                "`initialDelay`: @nestjs/schedule 12.0.1, before 12.0.2,",
                "8:49",
            ),
        ],
    );
    let (ok, stderr) = check("schedule-12-0-3", &body, Some("12.0.3"));
    assert!(ok, "{stderr}");
    // Before 12.0.4 the explorer registers the jobs of a `useExisting` alias once more.
    let alias = app(
        "@Injectable()\nexport class Jobs {\n  @Interval(10)\n  a() {}\n}\n",
        "Jobs, { provide: 'alias', useExisting: Jobs }",
        ROOT,
    );
    refused(
        "schedule-alias-12-0-3",
        &alias,
        Some("12.0.3"),
        &[(
            "a `useExisting` alias of `Jobs`, whose methods are scheduled: @nestjs/schedule 12.0.3, before 12.0.4,",
            "",
        )],
    );
    let (ok, stderr) = check("schedule-alias-12-0-4", &alias, None);
    assert!(ok, "{stderr}");
}
