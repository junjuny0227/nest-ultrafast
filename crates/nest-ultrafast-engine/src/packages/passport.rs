//! `@nestjs/passport`: its module contributes nothing to the container; what passport
//! does runs where the application's classes call it (`Op::Package`,
//! `nest_ultrafast_runtime::packages::passport`).

use nest_ultrafast_lir::packages::passport::SPECIFIER;
use nest_ultrafast_runtime::di::Factory;

use super::Package;

pub struct Passport;

impl Package for Passport {
    fn specifier(&self) -> &'static str {
        SPECIFIER
    }

    fn factory(
        &self,
        name: &str,
        _factory: &serde_json::Value,
        _data: &'static serde_json::Value,
    ) -> Result<Factory, String> {
        Err(format!("{SPECIFIER} has no class `{name}` to create"))
    }
}
