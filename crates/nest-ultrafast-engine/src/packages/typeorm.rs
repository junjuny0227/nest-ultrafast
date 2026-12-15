//! `@nestjs/typeorm`: the `DataSource` of each `TypeOrmModule.forRoot[Async]()`
//! (`nest_ultrafast_runtime::packages::typeorm`).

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
        _factory: &serde_json::Value,
        _data: &'static serde_json::Value,
    ) -> Result<Factory, String> {
        if name != DATA_SOURCE {
            return Err(format!("{SPECIFIER} has no class `{name}` to create"));
        }
        Ok(runtime::data_source())
    }
}
