//! `@nestjs/schedule` 12.x: `ScheduleModule.forRoot(options)` is a global module that
//! provides and exports `SchedulerRegistry` and has the explorer and orchestrator
//! (`nest_ultrafast_runtime::packages::schedule::Orchestrator`), which register the
//! application's `@Cron()`, `@Interval()` and `@Timeout()` methods in `onModuleInit`,
//! mount them in `onApplicationBootstrap` and stop them in `beforeApplicationShutdown`.
//! The build lists those methods (the package's data, [`engine::Data`]); the
//! orchestrator finds their instances at run time, as Nest's `DiscoveryService` does.

use serde::Deserialize;

use nest_ultrafast_lir::packages::{self as lir, schedule as engine};

use super::{ModuleShape, Package, PackageClass, PackageDep, PackageToken, Provided};
use crate::ir::{PackageModule, Program, ProviderEntry, Token};

pub struct Schedule;

const RUNTIME: &str = "packages::schedule";
/// The generated statics with the program's jobs and the plan of the orchestrator.
const JOBS: &str = "SCHEDULE_JOBS";
const PLAN: &str = "SCHEDULE_PLAN";

/// `forRoot()`'s options as `frontend/lib/packages/schedule.mjs` writes them.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Options {
    cron_jobs: Option<bool>,
    intervals: Option<bool>,
    timeouts: Option<bool>,
}

/// `@Cron(source, options)` as the frontend writes it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Cron {
    /// A string, or `{ env, fallback, operator }` (a module-level value Node reads from
    /// the environment where the class is defined).
    source: engine::Text,
    time_zone: Option<engine::Text>,
    utc_offset: Option<f64>,
    name: Option<String>,
    wait_for_completion: Option<bool>,
    threshold: Option<f64>,
    disabled: Option<bool>,
    initial_delay: Option<f64>,
    unref_timeout: Option<bool>,
    /// The switches of the cron @nestjs/schedule loads (`repeatedHourFix`, `southernJumpFix`).
    release: engine::Release,
}

/// `@Interval([name,] ms)` / `@Timeout([name,] ms)` as the frontend writes them.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Timer {
    name: Option<String>,
    ms: f64,
}

const DECORATORS: [&str; 3] = ["Cron", "Interval", "Timeout"];

fn parse(module: &PackageModule) -> Result<Options, String> {
    if module.method != "forRoot" {
        return Err(format!(
            "`{}.{}()` is not supported",
            module.export, module.method
        ));
    }
    serde_json::from_value(module.options.clone()).map_err(|error| {
        format!("the IR's options of `ScheduleModule.forRoot()` are invalid: {error}")
    })
}

/// `major.minor.patch` of an installed version, for the in-range checks.
fn release(version: &str) -> (u64, u64, u64) {
    let mut parts = version
        .split(['-', '+'])
        .next()
        .unwrap_or_default()
        .split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

/// The classes of the program that have scheduled methods, by IR id.
fn scheduled_classes(program: &Program) -> Vec<&str> {
    program
        .providers
        .iter()
        .map(|p| (&p.id, &p.methods))
        .chain(program.controllers.iter().map(|c| (&c.id, &c.methods)))
        .filter(|(_, methods)| {
            methods.iter().any(|method| {
                method.decorators.iter().any(|decorator| {
                    decorator.specifier == engine::SPECIFIER
                        && DECORATORS.contains(&decorator.name.as_str())
                })
            })
        })
        .map(|(id, _)| id.as_str())
        .collect()
}

/// Every scheduled method of every class, each class's methods in declaration order.
fn jobs(
    program: &Program,
    class_index: &dyn Fn(&str) -> Option<usize>,
) -> Result<Vec<engine::Job>, String> {
    let classes = program
        .providers
        .iter()
        .map(|p| (&p.id, &p.methods))
        .chain(program.controllers.iter().map(|c| (&c.id, &c.methods)));
    let mut out = Vec::new();
    for (id, methods) in classes {
        for method in methods {
            let mut found = method.decorators.iter().filter(|decorator| {
                decorator.specifier == engine::SPECIFIER
                    && DECORATORS.contains(&decorator.name.as_str())
            });
            let Some(decorator) = found.next() else {
                continue;
            };
            if found.next().is_some() {
                return Err(format!(
                    "`{}()` has more than one of `@Cron()`, `@Interval()` and `@Timeout()`: Nest schedules it by the topmost one only",
                    method.name
                ));
            }
            let class = class_index(id).ok_or_else(|| format!("unknown class `{id}`"))?;
            let invalid = |error: serde_json::Error| {
                format!("the IR's `@{}()` is invalid: {error}", decorator.name)
            };
            let kind = match decorator.name.as_str() {
                "Cron" => {
                    let cron: Cron =
                        serde_json::from_value(decorator.options.clone()).map_err(invalid)?;
                    let zone = match (cron.time_zone, cron.utc_offset) {
                        (Some(name), None) => engine::Zone::Named { name },
                        (None, Some(minutes)) => engine::Zone::UtcOffset { minutes },
                        (None, None) => engine::Zone::System,
                        (Some(_), Some(_)) => {
                            return Err("`@Cron()` with both `timeZone` and `utcOffset`".to_owned());
                        }
                    };
                    engine::Kind::Cron {
                        source: cron.source,
                        zone,
                        name: cron.name,
                        wait_for_completion: cron.wait_for_completion.unwrap_or(false),
                        threshold: cron.threshold,
                        disabled: cron.disabled.unwrap_or(false),
                        initial_delay: cron.initial_delay,
                        unref_timeout: cron.unref_timeout.unwrap_or(false),
                        release: cron.release,
                    }
                }
                other => {
                    let timer: Timer =
                        serde_json::from_value(decorator.options.clone()).map_err(invalid)?;
                    if other == "Interval" {
                        engine::Kind::Interval {
                            name: timer.name,
                            ms: timer.ms,
                        }
                    } else {
                        engine::Kind::Timeout {
                            name: timer.name,
                            ms: timer.ms,
                        }
                    }
                }
            };
            out.push(engine::Job {
                class: class as u32,
                method: method.name.clone(),
                kind,
            });
        }
    }
    Ok(out)
}

/// A Rust `Option<&'static str>`.
fn option_str(text: &Option<String>) -> String {
    match text {
        Some(text) => format!("Some({text:?})"),
        None => "None".to_owned(),
    }
}

/// A Rust `MountText` of the runtime.
fn mount_text(text: &engine::Text) -> String {
    match text {
        engine::Text::Constant(text) => format!("{RUNTIME}::MountText::Constant({text:?})"),
        engine::Text::Env(engine::EnvText {
            env,
            fallback,
            operator,
        }) => format!(
            "{RUNTIME}::MountText::Env {{ name: {env:?}, fallback: {fallback:?}, or: {} }}",
            *operator == engine::EnvOperator::Or
        ),
    }
}

/// A Rust `Option<f64>`.
fn option_f64(number: &Option<f64>) -> String {
    match number {
        Some(number) => format!("Some({number:?})"),
        None => "None".to_owned(),
    }
}

impl Package for Schedule {
    fn specifier(&self) -> &'static str {
        engine::SPECIFIER
    }

    fn versions(&self) -> &'static [&'static str] {
        &[">=12.0.0 <13.0.0"]
    }

    /// One `ScheduleModule.forRoot()` per application (each would register every job
    /// again), and before 12.0.4 no `useExisting` alias of a class with jobs (the
    /// explorer registered its jobs once more).
    fn check(&self, module: &PackageModule, program: &Program) -> Vec<String> {
        let mut problems: Vec<String> = parse(module).err().into_iter().collect();
        let calls = program
            .modules
            .iter()
            .filter(|m| {
                m.package
                    .as_ref()
                    .is_some_and(|p| p.specifier == engine::SPECIFIER)
            })
            .count();
        if calls > 1 {
            problems.push(
                "`ScheduleModule.forRoot()` is called more than once: one per application is supported (each module's explorer would register every job again)"
                    .to_owned(),
            );
        }
        if release(&module.version) < (12, 0, 4) {
            let scheduled = scheduled_classes(program);
            for provider in program.modules.iter().flat_map(|m| &m.providers) {
                if let ProviderEntry::UseExisting {
                    existing: Token::Class { id, name },
                    ..
                } = provider
                    && scheduled.contains(&id.as_str())
                {
                    problems.push(format!(
                        "a `useExisting` alias of `{name}`, whose methods are scheduled: {} {}, before 12.0.4, registers the jobs of an alias once more (an unnamed job runs twice, a named one fails the start), while 12.0.4 and later skip aliases, which nest-ultrafast reproduces: update {} to 12.0.4 or later",
                        engine::SPECIFIER,
                        module.version,
                        engine::SPECIFIER
                    ));
                }
            }
        }
        problems
    }

    fn layers(
        &self,
        _module: &PackageModule,
        _program: &Program,
    ) -> Result<Option<serde_json::Value>, String> {
        Ok(None)
    }

    fn data(
        &self,
        program: &Program,
        class_index: &dyn Fn(&str) -> Option<usize>,
    ) -> Result<serde_json::Value, String> {
        let options = program
            .modules
            .iter()
            .filter_map(|m| m.package.as_ref())
            .find(|p| p.specifier == engine::SPECIFIER)
            .map(parse)
            .transpose()?
            .unwrap_or_default();
        Ok(lir::write(&engine::Data {
            options: engine::Options {
                cron_jobs: options.cron_jobs.unwrap_or(true),
                intervals: options.intervals.unwrap_or(true),
                timeouts: options.timeouts.unwrap_or(true),
            },
            jobs: jobs(program, class_index)?,
        }))
    }

    /// `{ global: true, module: ScheduleModule, imports: [DiscoveryModule], providers:
    /// [ScheduleExplorer, SchedulerMetadataAccessor, SchedulerOrchestrator,
    /// SchedulerRegistry, { provide: SCHEDULE_MODULE_OPTIONS, ... }], exports:
    /// [SchedulerRegistry] }`, as far as it is observable: the registry and the explorer
    /// with the orchestrator, one class.
    fn module(&self, module: &PackageModule, id: &str) -> Result<ModuleShape, String> {
        parse(module)?;
        let registry = format!("{id}:{}", engine::REGISTRY);
        let orchestrator = format!("{id}:{}", engine::ORCHESTRATOR);
        Ok(ModuleShape {
            global: true,
            classes: vec![
                PackageClass {
                    key: orchestrator.clone(),
                    name: engine::ORCHESTRATOR.to_owned(),
                    deps: vec![PackageDep {
                        token: PackageToken::Class(engine::REGISTRY.to_owned()),
                        optional: false,
                    }],
                    factory: Some(lir::no_data()),
                },
                PackageClass {
                    key: registry.clone(),
                    name: engine::REGISTRY.to_owned(),
                    deps: Vec::new(),
                    factory: Some(lir::no_data()),
                },
            ],
            providers: vec![
                (
                    PackageToken::Class(orchestrator.clone()),
                    Provided::Class(orchestrator),
                ),
                (
                    PackageToken::Class(engine::REGISTRY.to_owned()),
                    Provided::Class(registry),
                ),
            ],
            exports: vec![PackageToken::Class(engine::REGISTRY.to_owned())],
        })
    }

    fn classes(&self) -> Vec<PackageClass> {
        // `SchedulerRegistry`, the token.
        vec![PackageClass {
            key: engine::REGISTRY.to_owned(),
            name: engine::REGISTRY.to_owned(),
            deps: Vec::new(),
            factory: None,
        }]
    }

    fn rust_factory(
        &self,
        name: &str,
        _factory: &serde_json::Value,
        _data: &serde_json::Value,
    ) -> Result<String, String> {
        match name {
            engine::REGISTRY => Ok(format!(
                "Factory::new({RUNTIME}::Registry::construct).dispatch({RUNTIME}::Registry::dispatch)"
            )),
            engine::ORCHESTRATOR => Ok(format!(
                "Factory::new(|deps| {RUNTIME}::Orchestrator::construct(deps, {PLAN})).on_module_init({RUNTIME}::Orchestrator::explore).on_application_bootstrap({RUNTIME}::Orchestrator::mount).before_application_shutdown(|i, _| {RUNTIME}::Orchestrator::shutdown(i))"
            )),
            other => Err(format!(
                "{} has no class `{other}` to create",
                engine::SPECIFIER
            )),
        }
    }

    /// `static SCHEDULE_JOBS: &[Mount]` and `static SCHEDULE_PLAN: Plan`.
    fn rust_items(&self, data: &serde_json::Value) -> Result<String, String> {
        let found: engine::Data = lir::read(data, "the scheduled methods")?;
        let mut out = String::new();
        out.push_str(
            "/// Every `@Cron()`, `@Interval()` and `@Timeout()` method of the application.\n",
        );
        out.push_str(&format!("static {JOBS}: &[{RUNTIME}::Mount] = &[\n"));
        for job in &found.jobs {
            let kind = match &job.kind {
                engine::Kind::Cron {
                    source,
                    zone,
                    name,
                    wait_for_completion,
                    threshold,
                    disabled,
                    initial_delay,
                    unref_timeout,
                    release,
                } => {
                    let zone = match zone {
                        engine::Zone::System => format!("{RUNTIME}::MountZone::System"),
                        engine::Zone::Named { name } => {
                            format!("{RUNTIME}::MountZone::Named({})", mount_text(name))
                        }
                        engine::Zone::UtcOffset { minutes } => {
                            format!("{RUNTIME}::MountZone::UtcOffset({minutes:?})")
                        }
                    };
                    format!(
                        "{RUNTIME}::MountKind::Cron {{ source: {}, zone: {zone}, name: {}, wait_for_completion: {wait_for_completion}, threshold: {}, disabled: {disabled}, initial_delay: {}, unref_timeout: {unref_timeout}, release: {RUNTIME}::cron::CronRelease {{ repeated_hour_fix: {}, southern_jump_fix: {} }} }}",
                        mount_text(source),
                        option_str(name),
                        option_f64(threshold),
                        option_f64(initial_delay),
                        release.repeated_hour_fix,
                        release.southern_jump_fix,
                    )
                }
                engine::Kind::Interval { name, ms } => format!(
                    "{RUNTIME}::MountKind::Interval {{ name: {}, ms: {ms:?} }}",
                    option_str(name)
                ),
                engine::Kind::Timeout { name, ms } => format!(
                    "{RUNTIME}::MountKind::Timeout {{ name: {}, ms: {ms:?} }}",
                    option_str(name)
                ),
            };
            out.push_str(&format!(
                "    {RUNTIME}::Mount {{ class: {}, method: {:?}, kind: {kind} }},\n",
                job.class, job.method
            ));
        }
        out.push_str("];\n");
        out.push_str(&format!(
            "static {PLAN}: {RUNTIME}::Plan = {RUNTIME}::Plan {{ cron_jobs: {}, intervals: {}, timeouts: {}, jobs: {JOBS} }};\n",
            found.options.cron_jobs, found.options.intervals, found.options.timeouts
        ));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(options: serde_json::Value) -> PackageModule {
        PackageModule {
            specifier: engine::SPECIFIER.to_owned(),
            version: "12.0.4".to_owned(),
            export: "ScheduleModule".to_owned(),
            method: "forRoot".to_owned(),
            options,
        }
    }

    #[test]
    fn for_root_is_global_and_exports_the_registry() {
        let shape = Schedule.module(&call(serde_json::json!({})), "m1").unwrap();
        assert!(shape.global);
        let keys: Vec<_> = shape.classes.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["m1:SchedulerOrchestrator", "m1:SchedulerRegistry"]);
        assert_eq!(
            shape.exports,
            [PackageToken::Class("SchedulerRegistry".to_owned())]
        );
        assert!(
            parse(&call(serde_json::json!({ "other": true })))
                .unwrap_err()
                .contains("unknown field `other`")
        );
        assert_eq!(release("12.0.3"), (12, 0, 3));
        assert!(release("12.0.3") < (12, 0, 4));
    }

    /// A string of `@Cron()` read from the environment (M17b): `{ env, fallback, operator }`
    /// in the IR, a constant stays a plain string, and the generated plan reads either.
    #[test]
    fn cron_texts_read_from_the_environment_reach_the_plan() {
        let cron: Cron = serde_json::from_value(serde_json::json!({
            "source": { "env": "CRON", "fallback": "0 0 * * * *", "operator": "??" },
            "timeZone": { "env": "ZONE", "fallback": "Asia/Seoul", "operator": "||" },
            "release": { "repeatedHourFix": false, "southernJumpFix": false },
        }))
        .unwrap();
        assert_eq!(
            mount_text(&cron.source),
            "packages::schedule::MountText::Env { name: \"CRON\", fallback: \"0 0 * * * *\", or: false }"
        );
        assert_eq!(
            mount_text(cron.time_zone.as_ref().unwrap()),
            "packages::schedule::MountText::Env { name: \"ZONE\", fallback: \"Asia/Seoul\", or: true }"
        );
        assert_eq!(
            mount_text(&"* * * * *".into()),
            "packages::schedule::MountText::Constant(\"* * * * *\")"
        );
        let other = serde_json::json!({ "env": "X", "fallback": "y", "operator": "&&" });
        assert!(serde_json::from_value::<engine::Text>(other).is_err());
        let constant = lir::write(&engine::Text::from("* * * * *"));
        assert_eq!(constant, serde_json::json!("* * * * *"));
    }
}
