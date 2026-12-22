//! `@nestjs/schedule`: the `SchedulerRegistry` and the orchestrator of each
//! `ScheduleModule.forRoot()` (`nest_ultrafast_runtime::packages::schedule`), with the
//! program's `@Cron()`, `@Interval()` and `@Timeout()` methods.

use nest_ultrafast_lir::packages::{self as data, schedule::*};
use nest_ultrafast_runtime::{di::Factory, packages::schedule as runtime};

use super::Package;

pub struct Schedule;

/// A string the runtime keeps for the whole run, as generated code has them.
fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn text(text: Text) -> runtime::MountText {
    match text {
        Text::Constant(text) => runtime::MountText::Constant(leak(text)),
        Text::Env(EnvText {
            env,
            fallback,
            operator,
        }) => runtime::MountText::Env {
            name: leak(env),
            fallback: leak(fallback),
            or: operator == EnvOperator::Or,
        },
    }
}

fn plan(found: Data) -> runtime::Plan {
    let jobs: Vec<runtime::Mount> = found
        .jobs
        .into_iter()
        .map(|job| runtime::Mount {
            class: job.class as usize,
            method: leak(job.method),
            kind: match job.kind {
                Kind::Cron {
                    source,
                    zone,
                    name,
                    wait_for_completion,
                    threshold,
                    disabled,
                    initial_delay,
                    unref_timeout,
                    release,
                } => runtime::MountKind::Cron {
                    source: text(source),
                    zone: match zone {
                        Zone::System => runtime::MountZone::System,
                        Zone::Named { name } => runtime::MountZone::Named(text(name)),
                        Zone::UtcOffset { minutes } => runtime::MountZone::UtcOffset(minutes),
                    },
                    name: name.map(leak),
                    wait_for_completion,
                    threshold,
                    disabled,
                    initial_delay,
                    unref_timeout,
                    release: runtime::cron::CronRelease {
                        repeated_hour_fix: release.repeated_hour_fix,
                        southern_jump_fix: release.southern_jump_fix,
                    },
                },
                Kind::Interval { name, ms } => runtime::MountKind::Interval {
                    name: name.map(leak),
                    ms,
                },
                Kind::Timeout { name, ms } => runtime::MountKind::Timeout {
                    name: name.map(leak),
                    ms,
                },
            },
        })
        .collect();
    runtime::Plan {
        cron_jobs: found.options.cron_jobs,
        intervals: found.options.intervals,
        timeouts: found.options.timeouts,
        jobs: Box::leak(jobs.into_boxed_slice()),
    }
}

impl Package for Schedule {
    fn specifier(&self) -> &'static str {
        SPECIFIER
    }

    fn factory(
        &self,
        name: &str,
        _factory: &serde_json::Value,
        data: &'static serde_json::Value,
    ) -> Result<Factory, String> {
        match name {
            REGISTRY => Ok(
                Factory::new(runtime::Registry::construct).dispatch(runtime::Registry::dispatch)
            ),
            ORCHESTRATOR => {
                let plan = plan(data::read(data, "the scheduled methods")?);
                Ok(
                    Factory::new(move |deps| runtime::Orchestrator::construct(deps, plan))
                        .on_module_init(runtime::Orchestrator::explore)
                        .on_application_bootstrap(runtime::Orchestrator::mount)
                        .before_application_shutdown(|i, _| runtime::Orchestrator::shutdown(i)),
                )
            }
            other => Err(format!("{SPECIFIER} has no class `{other}` to create")),
        }
    }
}
