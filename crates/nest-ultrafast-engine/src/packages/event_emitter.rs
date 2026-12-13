//! `@nestjs/event-emitter`: the `EventEmitter2` and the `EventSubscribersLoader` of each
//! `EventEmitterModule.forRoot()` (`nest_ultrafast_runtime::packages::event_emitter`),
//! with the program's `@OnEvent()` listeners.

use nest_ultrafast_lir::packages::{self as data, event_emitter::*};
use nest_ultrafast_runtime::{di::Factory, packages::event_emitter as runtime};

use super::Package;

pub struct EventEmitter;

impl Package for EventEmitter {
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
            EVENT_EMITTER => Ok(Factory::new(runtime::EventEmitter::construct)
                .dispatch(runtime::EventEmitter::dispatch)),
            LOADER => {
                let found: Data = data::read(data, "the `@OnEvent()` listeners")?;
                // The runtime takes them as `&'static`, as generated code has them.
                let listens: &'static [runtime::Listen] = Box::leak(
                    found
                        .listeners
                        .into_iter()
                        .map(|l| runtime::Listen {
                            class: l.class as usize,
                            method: Box::leak(l.method.into_boxed_str()),
                            event: Box::leak(l.event.into_boxed_str()),
                            priority: l.priority,
                            prepend: l.prepend,
                        })
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                );
                Ok(Factory::new(runtime::Loader::construct)
                    .on_application_bootstrap(move |i| runtime::Loader::bootstrap(i, listens))
                    .on_application_shutdown(|i, _| runtime::Loader::shutdown(i)))
            }
            other => Err(format!("{SPECIFIER} has no class `{other}` to create")),
        }
    }
}
