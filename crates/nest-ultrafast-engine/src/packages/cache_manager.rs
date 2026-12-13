//! `@nestjs/cache-manager`: the `CACHE_MANAGER` of each `CacheModule.register()` and
//! `CacheInterceptor` (`nest_ultrafast_runtime::packages::cache_manager`).

use nest_ultrafast_lir::packages::{self as data, cache_manager::*};
use nest_ultrafast_runtime::{di::Factory, packages::cache_manager as runtime};

use super::{Enhancer, InstanceOf, Kind, Package};

pub struct CacheManager;

impl Package for CacheManager {
    fn specifier(&self) -> &'static str {
        SPECIFIER
    }

    fn factory(
        &self,
        name: &str,
        factory: &serde_json::Value,
        _data: &'static serde_json::Value,
    ) -> Result<Factory, String> {
        match name {
            CACHE_MANAGER => {
                let options: data::cache_manager::CacheManager =
                    data::read(factory, "the `CACHE_MANAGER` of `CacheModule.register()`")?;
                Ok(
                    Factory::new(move |_| runtime::Cache::construct(options.ttl))
                        .dispatch(runtime::Cache::dispatch),
                )
            }
            CACHE_INTERCEPTOR => Ok(Factory::new(runtime::CacheInterceptor::construct)),
            other => Err(format!("{SPECIFIER} has no class `{other}` to create")),
        }
    }

    fn enhancer(
        &self,
        name: &str,
        kind: Kind,
        instance: InstanceOf<'_>,
    ) -> Result<Enhancer, String> {
        if name != CACHE_INTERCEPTOR || kind != Kind::Interceptor {
            return Err(format!("`{name}` of {SPECIFIER} is no such enhancer"));
        }
        let interceptor = instance.container.instance::<runtime::CacheInterceptor>(
            instance.module,
            instance.class,
            instance.role,
        );
        Ok(Enhancer::Interceptor(runtime::interceptor(interceptor)))
    }
}
