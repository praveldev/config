//! `#[derive(FromEnv)]`: a struct read from the settings, as a syntax shell over `EnvReader` of `pravel-config`.
//!
//! Use it through `pravel-config`, which re-exports it. The generated code refers to `::pravel_config`.

mod from_env;
#[cfg(test)]
mod tests;

use proc_macro::TokenStream;

/// Reads a struct from the environment and the `.env` files (`registerAs` with `ConfigType`).
///
/// ```
/// # use std::net::SocketAddr;
/// # use pravel_config::{ConfigService, Secret};
/// # use pravel_config_macros::FromEnv;
/// #[derive(FromEnv)]
/// #[env(prefix = "SHOP_")]
/// struct Config {
///     /// The variable `SHOP_JWT_SECRET`, which must be set.
///     jwt_secret: Secret<String>,
///     /// The variable `HTTP_ADDRESS`: the prefix is only for names taken from fields.
///     #[env("HTTP_ADDRESS", default = "127.0.0.1:3000")]
///     address: SocketAddr,
///     /// Another expression than a text is the value itself.
///     #[env(default = 5)]
///     retries: u8,
///     /// May be missing.
///     sentry_dsn: Option<String>,
///     /// Another struct with the derive.
///     #[env(nested)]
///     database: DatabaseConfig,
/// }
///
/// #[derive(FromEnv)]
/// struct DatabaseConfig {
///     database_url: String,
/// }
///
/// let env = ConfigService::from_vars([("SHOP_JWT_SECRET", "s3cret"), ("DATABASE_URL", "postgres://db")]);
/// let config = env.read::<Config>()?;
/// assert_eq!(config.retries, 5);
/// assert_eq!(config.database.database_url, "postgres://db");
/// # Ok::<(), pravel_config::ConfigError>(())
/// ```
///
/// Each field becomes one call on the reader. All of them run before the struct is built, so one error lists every
/// problem:
///
/// | Written | Becomes |
/// |---|---|
/// | nothing, on `jwt_secret` | `env.required("JWT_SECRET")` |
/// | `#[env("NAME")]` | `env.required("NAME")` |
/// | `#[env(default = "text")]` | `env.or_text(.., "text")`, which decodes the text like a variable |
/// | `#[env(default = expression)]` | `env.or(.., expression)` |
/// | `#[env(nested)]` | `env.nested()` |
///
/// A struct that implements `Validate` is validated after it is read, and the broken rules are problems too.
#[proc_macro_derive(FromEnv, attributes(env))]
pub fn from_env(item: TokenStream) -> TokenStream {
    from_env::expand(item.into()).into()
}
