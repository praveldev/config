//! The modules that provide the settings.

use std::{marker::PhantomData, sync::Arc};

use pravel::{Export, Module, ModuleOptions, OptionsModule, ProviderCell, Result};

use crate::{
    options::{ConfigModuleOptions, DefaultConfig},
    reader::FromEnv,
    service::ConfigService,
};

/// Provides and exports [`ConfigService`] (`ConfigModule.forRoot`). Import it where it is used; it is created once
/// for the application, with the options of `O`.
pub struct ConfigModule<O: ModuleOptions<Options = ConfigModuleOptions> = DefaultConfig> {
    service: Arc<ConfigService>,
    marker: PhantomData<fn() -> O>,
}

impl<O: ModuleOptions<Options = ConfigModuleOptions>> Module for ConfigModule<O> {
    type Imports = (Arc<OptionsModule<O>>,);

    /// Reads the files and the environment, and runs the checks of the options. Fails with every problem. Reads
    /// nothing when `ConfigService` is overridden in a test.
    async fn create((options,): Self::Imports) -> Result<Self> {
        let options = options.get::<ConfigModuleOptions>();
        let service = ProviderCell::<ConfigService>::new()
            .get_or_init(async {
                let service = ConfigService::load(&options)?;
                options.run_checks(&service)?;
                Ok(Arc::new(service))
            })
            .await?;
        Ok(Self {
            service,
            marker: PhantomData,
        })
    }
}

impl<O: ModuleOptions<Options = ConfigModuleOptions>> Export<ConfigService> for ConfigModule<O> {
    /// Returns the settings, the same for every importer.
    fn export(&self) -> Arc<ConfigService> {
        self.service.clone()
    }
}

/// Reads `T` at the start, and provides and exports it (`ConfigModule.forFeature` with `ConfigType`).
pub struct ConfigFeature<
    T: FromEnv,
    O: ModuleOptions<Options = ConfigModuleOptions> = DefaultConfig,
> {
    value: Arc<T>,
    marker: PhantomData<fn() -> O>,
}

impl<T: FromEnv, O: ModuleOptions<Options = ConfigModuleOptions>> Module for ConfigFeature<T, O> {
    type Imports = (Arc<ConfigModule<O>>,);

    /// Reads `T` from the settings. Fails with every problem of `T`. Reads nothing when `T` is overridden in a
    /// test.
    async fn create((config,): Self::Imports) -> Result<Self> {
        let service = config.get::<ConfigService>();
        let value = ProviderCell::<T>::new()
            .get_or_init(async { Ok(Arc::new(service.read::<T>()?)) })
            .await?;
        Ok(Self {
            value,
            marker: PhantomData,
        })
    }
}

impl<T: FromEnv, O: ModuleOptions<Options = ConfigModuleOptions>> Export<T>
    for ConfigFeature<T, O>
{
    /// Returns the settings struct, the same for every importer.
    fn export(&self) -> Arc<T> {
        self.value.clone()
    }
}
