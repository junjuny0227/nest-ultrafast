//! `@nestjs/jwt`: the `JwtService` of each `JwtModule`
//! (`nest_ultrafast_runtime::packages::jwt`).

use nest_ultrafast_lir::packages::jwt::*;
use nest_ultrafast_runtime::{di::Factory, packages::jwt as runtime};

use super::Package;

pub struct Jwt;

impl Package for Jwt {
    fn specifier(&self) -> &'static str {
        SPECIFIER
    }

    fn factory(
        &self,
        name: &str,
        _factory: &serde_json::Value,
        _data: &'static serde_json::Value,
    ) -> Result<Factory, String> {
        if name != SERVICE {
            return Err(format!("{SPECIFIER} has no class `{name}` to create"));
        }
        Ok(runtime::service())
    }
}
