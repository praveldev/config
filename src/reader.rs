//! Reading the fields of a struct from the settings, and collecting what is wrong with them.

use serde::de::DeserializeOwned;

use crate::{
    decode::{absent, decode},
    service::{ConfigService, Text},
};

/// A struct read from the settings. `#[derive(FromEnv)]` implements it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be read from the settings",
    label = "not a struct that is read from the environment",
    note = "put `#[derive(FromEnv)]` on it"
)]
pub trait FromEnv: Send + Sync + Sized + 'static {
    /// Reads every field, and only then builds the struct, so that all problems are found. `None` after a problem.
    fn from_env(env: &mut EnvReader<'_>) -> Option<Self>;
}

/// Reads fields and collects their problems.
pub struct EnvReader<'a> {
    service: &'a ConfigService,
    problems: Vec<String>,
}

impl<'a> EnvReader<'a> {
    /// Starts a reader without problems.
    pub(crate) fn new(service: &'a ConfigService) -> Self {
        Self {
            service,
            problems: Vec::new(),
        }
    }

    /// Returns the problems found so far.
    pub(crate) fn into_problems(self) -> Vec<String> {
        self.problems
    }

    /// Returns the value of a decoding, or notes its problem.
    fn settle<T>(&mut self, decoded: Result<T, String>) -> Option<T> {
        match decoded {
            Ok(value) => Some(value),
            Err(problem) => {
                self.problems.push(problem);
                None
            }
        }
    }

    /// Decodes a variable that is set, or notes why it cannot be.
    fn decode_set<T: DeserializeOwned>(&mut self, name: &str, text: &Text) -> Option<T> {
        let decoded = match text {
            Text::Unicode(text) => decode(name, text),
            Text::NotUnicode => Err(format!("{name} is not valid Unicode")),
        };
        self.settle(decoded)
    }
}

impl EnvReader<'_> {
    /// Reads a variable. One that is not set is a problem, unless `T` is an `Option`.
    pub fn required<T: DeserializeOwned>(&mut self, name: &str) -> Option<T> {
        match self.service.lookup(name) {
            Some(text) => self.decode_set(name, text),
            None => {
                let missing = absent::<T>();
                if missing.is_none() {
                    self.problems.push(format!("{name} is not set"));
                }
                missing
            }
        }
    }

    /// Reads a variable, or returns `default` when it is not set.
    pub fn or<T: DeserializeOwned>(&mut self, name: &str, default: T) -> Option<T> {
        match self.service.lookup(name) {
            Some(text) => self.decode_set(name, text),
            None => Some(default),
        }
    }

    /// Reads a variable, or decodes `text` as if it were its value. A `text` that does not fit is a problem, always.
    pub fn or_text<T: DeserializeOwned>(&mut self, name: &str, text: &str) -> Option<T> {
        let default = decode::<T>(name, text);
        match self.service.lookup(name) {
            Some(set) => {
                if default.is_err() {
                    self.problems
                        .push(format!("the default of {name} is not valid"));
                }
                self.decode_set(name, set)
            }
            None => self.settle(default),
        }
    }

    /// Reads a group of settings.
    pub fn nested<T: FromEnv>(&mut self) -> Option<T> {
        T::from_env(self)
    }

    /// Adds a problem found by the application itself. It must not contain the value.
    pub fn problem(&mut self, message: impl Into<String>) {
        self.problems.push(message.into());
    }
}
