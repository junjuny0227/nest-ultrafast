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
/// with @nestjs/schedule at `version` (a copy of the repository's with that version;
/// `cron@4.3.5` fakes the application's own cron instead) or the repository's: success
/// and stderr.
fn check(name: &str, body: &str, version: Option<&str>) -> (bool, String) {
    check_files(
        name,
        &[("src/app.module.ts", &format!("{IMPORTS}{body}"))],
        version,
    )
}

/// [`check`] of an app with these files besides `tsconfig.json` and `src/main.ts`.
fn check_files(name: &str, files: &[(&str, &str)], version: Option<&str>) -> (bool, String) {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    let base = [("tsconfig.json", TSCONFIG), ("src/main.ts", MAIN)];
    for (path, text) in base.iter().chain(files) {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    if let Some(version) = version {
        let (package, version) = match version.split_once('@') {
            Some((package, version)) => (package, version),
            None => ("@nestjs/schedule", version),
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../node_modules");
        let to = app.join("node_modules").join(package);
        copy_dir(&root.join(package), &to);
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

/// Jobs made at run time (M17b): `new CronJob()`, `CronJob.from()`, `new CronTime()`, the
/// registry's `add*`/`get*` calls, a job's getters and `nextDate()` as a luxon `DateTime`.
const DYNAMIC: &str = "@Injectable()\nexport class Jobs {\n  constructor(private readonly registry: SchedulerRegistry) {}\n\n  add() {\n    this.registry.addCronJob('x', CronJob.from({ cronTime: '* * * * *', onTick: () => {} }));\n    this.registry.addInterval('i', setInterval(() => {}, 10));\n    return new CronJob('* * * * *', async () => {}, null, true, 'UTC').isActive;\n  }\n\n  next() {\n    return this.registry.getCronJob('x').nextDate().toISO();\n  }\n\n  timer() {\n    return new CronTime('0 9 * * *').getNextDateFrom(new Date(0), 'Asia/Seoul').toMillis() + this.registry.getIntervals().length;\n  }\n}\n";

#[test]
fn jobs_made_at_run_time_check() {
    let body = format!(
        "import {{ CronJob, CronTime }} from 'cron';\n{}",
        app(DYNAMIC, "Jobs", ROOT)
    );
    let (ok, stderr) = check("schedule-dynamic", &body, None);
    assert!(ok, "{stderr}");
    // Another cron release than 4.4.0, 4.4.1 and 4.4.2: the version message, located.
    refused(
        "schedule-dynamic-cron-4-3-5",
        &format!(
            "import {{ CronTime }} from 'cron';\n{}",
            app(
                "@Injectable()\nexport class Jobs {\n  a() {\n    return new CronTime('* * * * *').getTimeout();\n  }\n}\n",
                "Jobs",
                ROOT
            )
        ),
        Some("cron@4.3.5"),
        &[(
            "cron 4.3.5 is installed; nest-ultrafast supports 4.4.0, 4.4.1, 4.4.2",
            "7:38",
        )],
    );
}

#[test]
fn the_forms_of_run_time_jobs_cron_does_not_reproduce_are_refused() {
    refused(
        "schedule-dynamic-refused",
        &format!(
            "import {{ CronJob, CronTime }} from 'cron';\n{}",
            app(
                "@Injectable()\nexport class Jobs {\n  constructor(private readonly registry: SchedulerRegistry) {}\n\n  a() {\n    return new CronJob('* * * * *', () => {}, () => {}).isActive;\n  }\n\n  b() {\n    return new CronJob('* * * * *', () => {}, null, false, 'UTC', this).isActive;\n  }\n\n  c() {\n    return CronJob.from({ cronTime: '* * * * *', onTick: () => {}, errorHandler: () => {} }).isActive;\n  }\n\n  d() {\n    return new CronJob('* * * * *', 'ls').isActive;\n  }\n\n  e() {\n    return new CronJob(new Date(), () => {}).isActive;\n  }\n\n  f() {\n    const job: CronJob = new CronJob('* * * * *', () => job.start());\n    return job.isActive;\n  }\n\n  g(onTick: () => void) {\n    return new CronJob('* * * * *', onTick).isActive;\n  }\n\n  h() {\n    return this.registry.getCronJob('x').nextDate().toFormat('yyyy');\n  }\n\n  i() {\n    return `${new CronTime('* * * * *')}`;\n  }\n\n  j() {\n    return this.registry.getCronJob('x').cronTime;\n  }\n\n  k() {\n    return this.registry.getCronJob('x').nextDate().toISO({ suppressMilliseconds: true });\n  }\n\n  l() {\n    return CronTime.validateCronExpression('* * * * *').valid;\n  }\n}\n",
                "Jobs",
                ROOT,
            )
        ),
        None,
        &[
            (
                "`onComplete` of `new CronJob()` is not supported yet",
                "9:47",
            ),
            ("`context` of `new CronJob()` is not supported yet", "13:67"),
            (
                "`errorHandler` of `CronJob.from()` is not supported yet",
                "17:82",
            ),
            ("a command as `onTick` of `new CronJob()`", "21:37"),
            (
                "the time of `new CronJob()` must be a cron expression",
                "25:24",
            ),
            (
                "`job` is read by a function made while its own declaration is computed",
                "29:57",
            ),
            (
                "`onTick` of `new CronJob()` must be an arrow function written here",
                "34:37",
            ),
            (
                "`toFormat()` of `DateTime` (luxon) is not supported yet",
                "38:53",
            ),
            (
                "a `CronTime` of cron used as a number or a string is not supported",
                "42:15",
            ),
            (
                "`cronTime` of `CronJob` (cron) is not supported yet",
                "46:42",
            ),
            (
                "arguments of `toISO()` of `DateTime` (luxon) are not supported yet",
                "50:59",
            ),
            (
                "`validateCronExpression()` of `CronTime` (cron) is not supported yet",
                "54:21",
            ),
        ],
    );
}

#[test]
fn printing_a_luxon_date_time_is_refused_where_its_type_shows_it() {
    // luxon's `util.inspect` form names the host's locale; its ISO text (`toISO()`, a
    // template, `String()`, JSON) is reproduced.
    let body = app(
        "import { Logger } from '@nestjs/common';\nimport { CronTime } from 'cron';\n@Injectable()\nexport class Dates {\n  private readonly logger = new Logger('Dates');\n\n  private next() {\n    return new CronTime('0 0 9 1 1 *', 'UTC').sendAt();\n  }\n\n  a() {\n    console.log(this.next());\n  }\n\n  b() {\n    const dt = this.next();\n    console.error({ at: dt });\n  }\n\n  c() {\n    console.info('dates', [this.next()]);\n  }\n\n  d() {\n    this.logger.log(this.next());\n  }\n\n  e() {\n    this.logger.warn({ dt: this.next() });\n  }\n\n  f() {\n    const dt = this.next();\n    console.log(dt.toISO(), `${dt}`, String(dt), JSON.stringify({ dt, list: [dt] }));\n    this.logger.log(`next ${dt}`);\n    return { dt };\n  }\n}\n",
        "Dates",
        ROOT,
    );
    refused(
        "schedule-print-dates",
        &body,
        None,
        &[
            (
                "printing a luxon `DateTime` is not supported: luxon's `util.inspect` form of it (`DateTime { ts: ..., zone: ..., locale: en-US }`) names the default locale of the host (from `LANG` and `LC_ALL`), which nest-ultrafast does not reproduce: print `toISO()` instead",
                "14:17",
            ),
            (
                "printing a value that holds a luxon `DateTime` (its property `at`) is not supported",
                "19:21",
            ),
            (
                "printing a value that holds a luxon `DateTime` (an element) is not supported",
                "23:28",
            ),
            (
                "printing a luxon `DateTime` with Nest's logger is not supported: `ConsoleLogger` prints it with `util.inspect`, and luxon's",
                "27:21",
            ),
            (
                "printing a value that holds a luxon `DateTime` (its property `dt`) with Nest's logger is not supported",
                "31:24",
            ),
        ],
    );
    let (_, stderr) = check("schedule-print-dates", &body, None);
    for line in 34..=40 {
        let at = format!("src/app.module.ts:{line}:");
        assert!(!stderr.contains(&at), "a diagnostic at {at}:\n{stderr}");
    }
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

/// Arguments of `@Cron()` that are module-level values Node computes where the class is
/// defined (M17b): `process.env.NAME ?? 'text'` and `|| 'text'` as the expression and
/// `timeZone`, in place or through `const`s, which the runtime reads when it mounts the
/// job; and cron's `job.stop()`/`job.fireOnTick()` left alone (their promises never reject).
const MODULE_SCOPE: &str = "const EXPR = process.env.NU_EXPR ?? '0 0 * * * *';\nconst ZONE = process.env['NU_ZONE'] || 'Asia/Seoul';\nconst ALIAS = EXPR;\n@Injectable()\nexport class Jobs {\n  constructor(private readonly registry: SchedulerRegistry) {}\n\n  @Cron(ALIAS, { name: 'a', timeZone: ZONE })\n  a() {}\n\n  @Cron(process.env.NU_INLINE || CronExpression.EVERY_HOUR)\n  b() {}\n\n  settle() {\n    const job = this.registry.getCronJob('a');\n    job.fireOnTick();\n    job.stop();\n    return job.isActive;\n  }\n}\n";

#[test]
fn module_scope_arguments_and_settling_promises_check() {
    let (ok, stderr) = check(
        "schedule-module-scope",
        &app(MODULE_SCOPE, "Jobs", ROOT),
        None,
    );
    assert!(ok, "{stderr}");
}

#[test]
fn module_scope_arguments_node_reads_otherwise_are_refused() {
    refused(
        "schedule-module-scope-refused",
        &app(
            "@Injectable()\nexport class Jobs {\n  constructor(private readonly registry: SchedulerRegistry) {}\n\n  @Cron(process.env.NU_X!)\n  b() {}\n\n  @Cron('* * * * *', { name: process.env.NU_NAME ?? 'n' })\n  c() {}\n\n  @Interval(Number(process.env.NU_MS ?? 100))\n  d() {}\n\n  @Cron(process.env.NU_Y ?? (5 as any))\n  e() {}\n\n  async work() {}\n\n  f() {\n    this.work();\n    return 1;\n  }\n\n  g() {\n    const p = this.registry.getCronJob('a').stop();\n    return p === undefined;\n  }\n}\n",
            "Jobs",
            ROOT,
        ),
        None,
        &[
            (
                "`process.env.NU_X!` is not a literal: nest-ultrafast reads literals, module-level `const`s, enum members such as `CronExpression.X` here, and `process.env.NAME ?? 'text'`",
                "7:9",
            ),
            (
                "`name` of `@Cron()`: `process.env.NU_NAME ?? 'n'` is not a literal: nest-ultrafast reads literals, module-level `const`s, enum members such as `CronExpression.X` here",
                "10:30",
            ),
            (
                "the first argument of `@Interval()`: `Number(process.env.NU_MS ?? 100)` is not a literal",
                "13:13",
            ),
            (
                "the value of `process.env.NU_Y ?? ...` without the variable must be a constant string here",
                "16:29",
            ),
            (
                "`work` is async: its promise must be awaited or returned here",
                "22:5",
            ),
            ("this promise must be awaited or returned here", "27:15"),
        ],
    );
    // Next to @nestjs/config, whose env files load partway through loading the files.
    refused(
        "schedule-module-scope-config",
        &format!(
            "import {{ ConfigModule }} from '@nestjs/config';\n{}",
            app(
                MODULE_SCOPE,
                "Jobs",
                "ConfigModule.forRoot(), ScheduleModule.forRoot()"
            )
        ),
        None,
        &[(
            "the expression of `@Cron()` reads `process.env.NU_EXPR` where the class is defined: whether @nestjs/config has loaded the env files by then depends on the order Node loads the files in",
            "11:9",
        )],
    );
}

/// A constant of a file that is still loading when the decorator runs (a circular import):
/// `undefined` there in CommonJS, which `@Cron()` cannot take.
#[test]
fn module_scope_arguments_of_a_file_still_loading_are_refused() {
    let jobs = "import { Injectable } from '@nestjs/common';\nimport { Cron } from '@nestjs/schedule';\nimport { EXPR } from './settings';\n\n@Injectable()\nexport class Jobs {\n  @Cron(EXPR)\n  a() {}\n}\n";
    let settings = "import { Jobs } from './jobs';\n\nexport const EXPR = '* * * * *';\nexport const JOBS = [Jobs];\n";
    let module = "import { Module } from '@nestjs/common';\nimport { ScheduleModule } from '@nestjs/schedule';\nimport './settings';\nimport { Jobs } from './jobs';\n\n@Module({ imports: [ScheduleModule.forRoot()], providers: [Jobs] })\nexport class AppModule {}\n";
    let (ok, stderr) = check_files(
        "schedule-module-scope-circular",
        &[
            ("src/app.module.ts", module),
            ("src/settings.ts", settings),
            ("src/jobs.ts", jobs),
        ],
        None,
    );
    assert!(!ok, "accepted:\n{stderr}");
    let message = "the expression of `@Cron()`: `EXPR` is `undefined` when this decorator runs: its file is still loading (a circular import)";
    let at = stderr.lines().position(|line| line.contains(message));
    assert!(
        at.is_some_and(|i| stderr
            .lines()
            .nth(i + 1)
            .is_some_and(|next| next.contains("src/jobs.ts:7:9"))),
        "{stderr}"
    );
}
