//! `@nestjs/typeorm`: the `DataSource` of each `TypeOrmModule.forRoot[Async]()` and
//! the repositories of `forFeature()` (`nest_ultrafast_runtime::packages::typeorm`).

use nest_ultrafast_lir::packages::typeorm::*;
use nest_ultrafast_runtime::{di::Factory, packages::typeorm as runtime};

use super::Package;

pub struct TypeOrm;

impl Package for TypeOrm {
    fn specifier(&self) -> &'static str {
        SPECIFIER
    }

    fn factory(
        &self,
        name: &str,
        factory: &serde_json::Value,
        _data: &'static serde_json::Value,
    ) -> Result<Factory, String> {
        let text = |key: &str| -> Result<&'static str, String> {
            let value = factory[key]
                .as_str()
                .ok_or_else(|| format!("{SPECIFIER}: the factory of `{name}` has no `{key}`"))?;
            Ok(Box::leak(value.to_owned().into_boxed_str()))
        };
        if name == DATA_SOURCE {
            Ok(runtime::data_source(text("metadata")?))
        } else if name.ends_with(REPOSITORY) {
            Ok(runtime::repository(text("entity")?))
        } else {
            Err(format!("{SPECIFIER} has no class `{name}` to create"))
        }
    }
}
