//! The settings as they were at the start.

use std::{collections::HashMap, ffi::OsString, fmt};

use dotenv::{EnvLoader, EnvSequence, Error as DotenvError};
use serde::de::DeserializeOwned;

use crate::{
    decode::decode,
    error::ConfigError,
    options::ConfigModuleOptions,
    reader::{EnvReader, FromEnv},
};

/// The value of a variable: a text, or bytes that are not Unicode.
#[derive(Clone)]
pub(crate) enum Text {
    /// A text.
    Unicode(String),
    /// A value of the process that is not valid Unicode. It is never shown.
    NotUnicode,
}

/// The settings as they were at the start (`ConfigService`).
pub struct ConfigService {
    values: HashMap<String, Text>,
}

impl ConfigService {
    /// Reads the files and the environment as `options` say. Fails when a file cannot be read or has a syntax
    /// error.
    pub fn load(options: &ConfigModuleOptions) -> Result<Self, ConfigError> {
        Self::load_with(options, std::env::vars_os())
    }

    /// Reads the files and takes `process` as the environment of the process, so that a test does not need to set
    /// variables (CF-1).
    pub(crate) fn load_with(
        options: &ConfigModuleOptions,
        process: impl IntoIterator<Item = (OsString, OsString)>,
    ) -> Result<Self, ConfigError> {
        let mut values: HashMap<String, Text> = HashMap::new();
        let mut problems = Vec::new();
        for path in options.files() {
            // `InputOnly` never reads the environment, and the first file that has a variable wins (CF-1).
            let loaded = EnvLoader::with_path(path)
                .sequence(EnvSequence::InputOnly)
                .load();
            match loaded {
                Ok(variables) => {
                    for (name, value) in variables {
                        values.entry(name).or_insert(Text::Unicode(value));
                    }
                }
                Err(error) if error.not_found() => {
                    tracing::debug!(file = %path.display(), "env file does not exist, skipped");
                }
                Err(DotenvError::Parse(error, _)) => problems.push(format!(
                    "{}: syntax error at line {}, column {}",
                    path.display(),
                    error.line(),
                    error.column()
                )),
                Err(DotenvError::Io(error, _)) => {
                    problems.push(format!("{}: cannot be read: {error}", path.display()));
                }
                Err(_) => problems.push(format!("{}: cannot be read", path.display())),
            }
        }
        if !problems.is_empty() {
            return Err(ConfigError::new(problems));
        }
        for (name, value) in process {
            let Ok(name) = name.into_string() else {
                continue;
            };
            let value = value.into_string().map_or(Text::NotUnicode, Text::Unicode);
            values.insert(name, value);
        }
        Ok(Self { values })
    }

    /// Creates a service with these variables only, for tests.
    pub fn from_vars<K: Into<String>, V: Into<String>>(
        vars: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        let values = vars
            .into_iter()
            .map(|(name, value)| (name.into(), Text::Unicode(value.into())))
            .collect();
        Self { values }
    }

    /// Returns what is stored for a variable.
    pub(crate) fn lookup(&self, name: &str) -> Option<&Text> {
        self.values.get(name)
    }

    /// Returns a variable, or `None` when it is not set (`get`). Fails when it does not fit `T`.
    pub fn get<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>, ConfigError> {
        match self.lookup(name) {
            None => Ok(None),
            Some(Text::Unicode(text)) => decode(name, text).map(Some).map_err(ConfigError::one),
            Some(Text::NotUnicode) => Err(ConfigError::one(format!("{name} is not valid Unicode"))),
        }
    }

    /// Returns a variable, or `default` when it is not set (`get` with a default). Fails when it does not fit `T`.
    pub fn get_or<T: DeserializeOwned>(&self, name: &str, default: T) -> Result<T, ConfigError> {
        Ok(self.get(name)?.unwrap_or(default))
    }

    /// Returns a variable (`getOrThrow`). Fails when it is not set or does not fit `T`.
    pub fn get_or_throw<T: DeserializeOwned>(&self, name: &str) -> Result<T, ConfigError> {
        self.get(name)?
            .ok_or_else(|| ConfigError::one(format!("{name} is not set")))
    }

    /// Reads a whole struct. Fails with every problem of it.
    pub fn read<T: FromEnv>(&self) -> Result<T, ConfigError> {
        let mut reader = EnvReader::new(self);
        let value = T::from_env(&mut reader);
        let problems = reader.into_problems();
        match value {
            Some(value) if problems.is_empty() => Ok(value),
            _ if !problems.is_empty() => Err(ConfigError::new(problems)),
            _ => Err(ConfigError::one(format!(
                "`{}` could not be read",
                type_label::<T>()
            ))),
        }
    }
}

impl fmt::Debug for ConfigService {
    /// Writes the names of the variables, in order, and never a value.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut names: Vec<&str> = self.values.keys().map(String::as_str).collect();
        names.sort_unstable();
        f.debug_struct("ConfigService")
            .field("variables", &names)
            .finish()
    }
}

/// Returns the name of a type without its path and generic arguments.
fn type_label<T>() -> &'static str {
    let full = std::any::type_name::<T>();
    let head = full.split('<').next().unwrap_or(full);
    head.rsplit("::").next().unwrap_or(head)
}
