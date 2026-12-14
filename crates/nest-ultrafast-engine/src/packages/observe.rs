//! `@nestjs/observe`: the `ObserveAgentWorker` of `ObserveModule.forRoot()`
//! (`nest_ultrafast_runtime::packages::observe`), with whether the application passed
//! the `instrument`.

use nest_ultrafast_lir::packages::{self as data, observe::*};
use nest_ultrafast_runtime::{di::Factory, packages::observe as runtime};

use super::Package;

pub struct Observe;

fn credential(credential: Credential) -> runtime::Credential {
    runtime::Credential {
        env: credential.env.map(|read| runtime::EnvRead {
            name: read.name,
            empty_falls_back: read.empty_falls_back,
        }),
        value: credential.value,
    }
}

impl Package for Observe {
    fn specifier(&self) -> &'static str {
        SPECIFIER
    }

    fn factory(
        &self,
        name: &str,
        factory: &serde_json::Value,
        data: &'static serde_json::Value,
    ) -> Result<Factory, String> {
        if name != AGENT {
            return Err(format!("{SPECIFIER} has no class `{name}` to create"));
        }
        let agent: Agent = data::read(factory, "the options of `ObserveModule.forRoot()`")?;
        let found: Data = data::read(data, "the data of @nestjs/observe")?;
        Ok(runtime::agent(runtime::Options {
            app_key: credential(agent.app_key),
            app_secret: credential(agent.app_secret),
            enabled: agent.enabled,
            instrument: found.instrument,
        }))
    }
}
