//! `@nestjs/throttler`: the in-memory `ThrottlerStorageService` of each
//! `ThrottlerModule` (`nest_ultrafast_runtime::packages::throttler`). `ThrottlerGuard`
//! is the application's own class in the program (the frontend writes it), so the
//! package makes no enhancer here.

use nest_ultrafast_lir::packages::{self as data, throttler::*};
use nest_ultrafast_runtime::{di::Factory, packages::throttler as runtime};

use super::Package;

pub struct Throttler;

impl Package for Throttler {
    fn specifier(&self) -> &'static str {
        SPECIFIER
    }

    fn factory(
        &self,
        name: &str,
        factory: &serde_json::Value,
        _data: &'static serde_json::Value,
    ) -> Result<Factory, String> {
        if name != STORAGE_SERVICE {
            return Err(format!("{SPECIFIER} has no class `{name}` to create"));
        }
        let storage: Storage = data::read(factory, "the storage of `ThrottlerModule`")?;
        let reset_before_hit = storage.reset_before_hit;
        Ok(
            Factory::new(move |_| runtime::Storage::construct(reset_before_hit))
                .dispatch(runtime::Storage::dispatch),
        )
    }
}
