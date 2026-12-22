//! How `ConfigModule` reads the settings.

use std::{future::Future, path::PathBuf};

use pravel::{ModuleOptions, Result};

use crate::{error::ConfigError, reader::FromEnv, service::ConfigService};

/// Checks one type against the settings, for [`ConfigModuleOptions::check`].
type Check = fn(&ConfigService) -> Result<(), ConfigError>;

/// How `ConfigModule` reads the settings (the options of `forRoot`).
#[derive(Clone, Debug)]
pub struct ConfigModuleOptions {
    files: Vec<PathBuf>,
    ignore_env_file: bool,
    checks: Vec<Check>,
}

impl ConfigModuleOptions {
    /// Reads `.env` of the working directory and the environment.
    pub fn new() -> Self {
        Self {
            files: vec![PathBuf::from(".env")],
            ignore_env_file: false,
            checks: Vec::new(),
        }
    }

    /// Reads these files instead of `.env` (`envFilePath`). The first file that has a variable wins.
    pub fn env_file_path<P: Into<PathBuf>>(mut self, paths: impl IntoIterator<Item = P>) -> Self {
        self.files = paths.into_iter().map(Into::into).collect();
        self
    }

    /// Reads the environment only (`ignoreEnvFile`).
    pub fn ignore_env_file(mut self, ignore: bool) -> Self {
        self.ignore_env_file = ignore;
        self
    }

    /// Checks `T` at the start, together with the other checks (`validate`), so that one error lists all problems.
    pub fn check<T: FromEnv>(mut self) -> Self {
        self.checks.push(|service| service.read::<T>().map(drop));
        self
    }

    /// Returns the files to read, in order. None when the files are ignored.
    pub(crate) fn files(&self) -> &[PathBuf] {
        if self.ignore_env_file {
            &[]
        } else {
            &self.files
        }
    }

    /// Runs every check and fails with the problems of all of them.
    pub(crate) fn run_checks(&self, service: &ConfigService) -> Result<(), ConfigError> {
        let problems: Vec<String> = self
            .checks
            .iter()
            .filter_map(|check| check(service).err())
            .flat_map(|error| error.problems().to_vec())
            .collect();
        if problems.is_empty() {
            Ok(())
        } else {
            Err(ConfigError::new(problems))
        }
    }
}

impl Default for ConfigModuleOptions {
    /// Same as [`ConfigModuleOptions::new`].
    fn default() -> Self {
        Self::new()
    }
}

/// The options of `ConfigModule` when it is written without any: `ConfigModuleOptions::new()`.
pub struct DefaultConfig;

impl ModuleOptions for DefaultConfig {
    type Options = ConfigModuleOptions;
    type Imports = ();

    /// Returns `ConfigModuleOptions::new()`.
    fn create((): ()) -> impl Future<Output = Result<ConfigModuleOptions>> + Send {
        std::future::ready(Ok(ConfigModuleOptions::new()))
    }
}
