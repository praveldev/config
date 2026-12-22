//! Configuration for pravel, the counterpart of `@nestjs/config`.
//!
//! [`ConfigModule`] reads `.env` files and the environment once, while modules are created, and provides
//! [`ConfigService`]. [`ConfigFeature`] reads a struct that implements [`FromEnv`] and provides it as a provider
//! of its own type (`registerAs` with `ConfigType`). Errors list every problem and never a value; [`Secret`]
//! keeps a value out of `Debug` too.
//!
//! ```
//! use pravel_config::{ConfigService, EnvReader, FromEnv, Secret};
//!
//! struct Config {
//!     jwt_secret: Secret<String>,
//!     port: u16,
//! }
//!
//! impl FromEnv for Config {
//!     /// Reads the settings of the application.
//!     fn from_env(env: &mut EnvReader<'_>) -> Option<Self> {
//!         let jwt_secret = env.required("JWT_SECRET");
//!         let port = env.or("PORT", 3000);
//!         Some(Self { jwt_secret: jwt_secret?, port: port? })
//!     }
//! }
//!
//! let service = ConfigService::from_vars([("JWT_SECRET", "s3cret")]);
//! let config: Config = service.read().unwrap();
//! assert_eq!(config.port, 3000);
//! assert_eq!(config.jwt_secret.expose(), "s3cret");
//! ```
//!
//! The process environment is read, never changed: `std::env::set_var` is `unsafe`, so a library that reads the
//! environment itself does not see the variables of `.env`.

#[doc(hidden)]
pub mod __private;
mod decode;
mod error;
#[cfg(test)]
mod leak_tests;
mod module;
mod options;
mod reader;
mod secret;
mod service;
#[cfg(test)]
mod tests;

pub use error::ConfigError;
pub use module::{ConfigFeature, ConfigModule};
pub use options::{ConfigModuleOptions, DefaultConfig};
/// The `#[derive(FromEnv)]` derive: a syntax shell over [`EnvReader`], of the same name as the trait, as in serde.
pub use pravel_config_macros::FromEnv;
pub use reader::{EnvReader, FromEnv};
pub use secret::Secret;
pub use service::ConfigService;

/// Compiles the Rust blocks of the README as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

/// Compiles the Rust blocks of the agent skill as doctests.
#[cfg(doctest)]
#[doc = include_str!("../skills/pravel-config/SKILL.md")]
pub struct SkillDoctests;
