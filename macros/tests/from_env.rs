//! `#[derive(FromEnv)]` compiled and run, next to the form without the macro.

#![deny(warnings, missing_docs)]

use std::{net::SocketAddr, time::Duration};

use pravel::Validate;
use pravel_config::{ConfigFeature, ConfigService, EnvReader, FromEnv, Secret};

/// Settings with every way to write a field.
#[derive(Debug, FromEnv)]
#[env(prefix = "SHOP_")]
#[allow(dead_code)]
struct Config {
    token: Secret<String>,
    #[env("HTTP_ADDRESS", default = "127.0.0.1:3000")]
    address: SocketAddr,
    #[env(default = 5)]
    retries: u8,
    #[env(default = Duration::from_secs(3).as_secs())]
    timeout: u64,
    sentry_dsn: Option<String>,
    tags: Vec<String>,
    #[env(nested)]
    limits: Limits,
    /// The names of fields may be raw or old, or those that the expansion uses.
    #[env(default = "a")]
    r#type: String,
    #[deprecated]
    #[env(default = 0)]
    old: u8,
    #[env(default = 1)]
    env: u8,
    #[env(default = 2)]
    settings: u8,
}

/// A group with a rule of its own.
#[derive(Debug, FromEnv)]
struct Limits {
    low: u8,
    high: u8,
}

impl Validate for Limits {
    /// Checks the order of the limits.
    fn validate(&self) -> Vec<String> {
        if self.low > self.high {
            return vec!["LOW must not be above HIGH".to_owned()];
        }
        Vec::new()
    }
}

/// The same as `Limits`, by hand.
struct Manual {
    low: u8,
    high: u8,
}

impl FromEnv for Manual {
    /// Reads and checks the limits.
    fn from_env(env: &mut EnvReader<'_>) -> Option<Self> {
        let low = env.required("LOW");
        let high = env.required("HIGH");
        let limits = Self {
            low: low?,
            high: high?,
        };
        if limits.low > limits.high {
            env.problem("LOW must not be above HIGH");
        }
        Some(limits)
    }
}

/// Lints of the user do not reach into the expansion: a field that is not in snake case, a deprecated struct.
#[deprecated]
#[derive(FromEnv)]
#[allow(non_snake_case, dead_code)]
struct Old {
    dbUrl: Option<String>,
}

/// The struct of the form of 1.4, with the derive.
#[derive(FromEnv)]
struct Shop {
    database_url: Secret<String>,
    #[env("SHOP_HTTP_ADDRESS", default = "127.0.0.1:3000")]
    http_address: SocketAddr,
}

/// The same as `Shop`, by hand.
struct ShopByHand {
    database_url: Secret<String>,
    http_address: SocketAddr,
}

impl FromEnv for ShopByHand {
    /// Reads the settings of the shop.
    fn from_env(env: &mut EnvReader<'_>) -> Option<Self> {
        let database_url = env.required("DATABASE_URL");
        let http_address = env.or_text("SHOP_HTTP_ADDRESS", "127.0.0.1:3000");
        Some(Self {
            database_url: database_url?,
            http_address: http_address?,
        })
    }
}

/// Secrets with a default or a value that does not fit.
#[derive(Debug, FromEnv)]
#[allow(dead_code)]
struct Secrets {
    #[env(default = "marker-default")]
    pin: Secret<u32>,
    key: Secret<u64>,
}

/// A struct without fields reads nothing.
#[derive(FromEnv)]
struct Empty {}

/// Returns the settings with these variables.
fn vars(list: &[(&str, &str)]) -> ConfigService {
    ConfigService::from_vars(list.iter().copied())
}

/// Names, prefixes, defaults and groups.
#[test]
fn reads_every_field() {
    let env = vars(&[
        ("SHOP_TOKEN", "abc"),
        ("SHOP_RETRIES", "7"),
        ("SHOP_TAGS", "a, b"),
        ("LOW", "1"),
        ("HIGH", "2"),
    ]);
    let config = env.read::<Config>().unwrap();
    assert_eq!(config.token.expose(), "abc");
    assert_eq!(config.address, SocketAddr::from(([127, 0, 0, 1], 3000)));
    assert_eq!((config.retries, config.timeout), (7, 3));
    assert_eq!(config.sentry_dsn, None);
    assert_eq!(config.tags, ["a", "b"]);
    assert_eq!((config.limits.low, config.limits.high), (1, 2));
    assert_eq!(
        (config.r#type.as_str(), config.env, config.settings),
        ("a", 1, 2)
    );
    assert!(env.read::<Empty>().is_ok());
}

/// CF-8, CF-9: all problems come in the order of the fields, and a rule of a group is one of them.
#[test]
fn lists_every_problem() {
    let env = vars(&[
        ("SHOP_RETRIES", "300"),
        ("SHOP_TAGS", ""),
        ("LOW", "3"),
        ("HIGH", "2"),
    ]);
    let error = env.read::<Config>().unwrap_err();
    let problems = error.problems();
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems[0].starts_with("SHOP_TOKEN "), "{problems:?}");
    assert!(problems[1].starts_with("SHOP_RETRIES "), "{problems:?}");
    assert_eq!(problems[2], "LOW must not be above HIGH");
}

/// The derive equals the form without it.
#[test]
fn equals_the_manual_form() {
    for list in [
        &[("LOW", "1"), ("HIGH", "2")][..],
        &[("LOW", "2"), ("HIGH", "1")],
        &[("LOW", "x")],
        &[],
    ] {
        let env = vars(list);
        let derived = env.read::<Limits>().map(|limits| (limits.low, limits.high));
        let manual = env.read::<Manual>().map(|limits| (limits.low, limits.high));
        assert_eq!(derived.as_ref().ok(), manual.as_ref().ok());
        let problems = |error: pravel_config::ConfigError| error.problems().to_vec();
        assert_eq!(
            derived.map_err(problems).err(),
            manual.map_err(problems).err()
        );
    }
}

/// The derive equals the form of 1.4, with values, defaults and problems.
#[test]
fn equals_the_form_of_the_spec() {
    for list in [
        &[("DATABASE_URL", "postgres://db")][..],
        &[("DATABASE_URL", "a"), ("SHOP_HTTP_ADDRESS", "0.0.0.0:80")],
        &[("SHOP_HTTP_ADDRESS", "x")],
    ] {
        let env = vars(list);
        let derived = env
            .read::<Shop>()
            .map(|shop| (shop.database_url, shop.http_address))
            .map_err(|error| error.problems().to_vec());
        let manual = env
            .read::<ShopByHand>()
            .map(|shop| (shop.database_url, shop.http_address))
            .map_err(|error| error.problems().to_vec());
        assert_eq!(derived, manual);
    }
}

/// CF-10: neither the default nor the value of a secret is in an error.
#[test]
fn never_shows_a_secret() {
    let env = vars(&[("KEY", "marker-value")]);
    let error = env.read::<Secrets>().unwrap_err();
    assert_eq!(error.problems().len(), 2, "{error}");
    for text in [error.to_string(), format!("{error:?}")] {
        assert!(!text.contains("marker"), "{text}");
    }
}

/// `ConfigFeature` takes a derived struct.
#[test]
fn fits_the_module() {
    /// Accepts a module.
    fn module<M: pravel::Module>() {}
    module::<ConfigFeature<Limits>>();
}
