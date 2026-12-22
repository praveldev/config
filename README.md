![Pravel Config: typed settings from the environment and .env](assets/banner.png)

# Pravel Config

[![CI](https://github.com/praveldev/config/actions/workflows/ci.yml/badge.svg)](https://github.com/praveldev/config/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![Rust 1.100+](https://img.shields.io/badge/rust-1.100%2B-orange.svg)](Cargo.toml)

> **Status: in development and not ready for production.** `pravel-config` is an extension of [Pravel](https://github.com/praveldev/pravel), a Rust framework with the structure of NestJS. It is not on crates.io, and its API may change before 1.0.

`pravel-config` is the counterpart of `@nestjs/config`. It reads `.env` files and the environment once, at the start, and gives you the settings as a typed struct. Every Rust block on this page is a doctest.

The crate is not on crates.io yet:

```toml
pravel-config = { git = "https://github.com/praveldev/config" }
```

## Settings of the application

NestJS:

```ts
export default registerAs('shop', () => ({ port: Number(process.env.PORT ?? 3000), secret: process.env.JWT_SECRET }));

@Module({ imports: [ConfigModule.forFeature(shopConfig)], providers: [Greeter] })
export class AppModule {}

@Injectable()
export class Greeter {
  constructor(@Inject(shopConfig.KEY) private config: ConfigType<typeof shopConfig>) {}
}
```

pravel:

```rust
use std::sync::Arc;

use pravel::prelude::*;
use pravel_config::{ConfigFeature, ConfigService, FromEnv, Secret};
use pravel_testing::Test;

/// The settings. A missing or wrong variable stops the start.
#[derive(FromEnv)]
pub struct ShopConfig {
    /// `JWT_SECRET`, which must be set. `Debug` writes `***`.
    pub jwt_secret: Secret<String>,
    /// `PORT`, 3000 when it is not set.
    #[env(default = 3000)]
    pub port: u16,
}

/// Uses the settings.
#[injectable]
impl Greeter {
    fn constructor(config: ShopConfig);

    /// Says where the shop listens.
    pub fn address() -> String {
        format!("port {}", self.config.port)
    }
}

/// The application.
#[module(imports = [ConfigFeature<ShopConfig>], providers = [Greeter], exports = [Greeter])]
pub struct AppModule;

/// Replaces the environment, so that the test does not depend on it.
#[pravel::main]
async fn main() -> Result<(), AppError> {
    let variables = ConfigService::from_vars([("JWT_SECRET", "s3cret")]);
    let module = Test::create_testing_module::<AppModule>()
        .override_provider::<ConfigService>()
        .use_value(Arc::new(variables))
        .compile()
        .await?;
    assert_eq!(module.get::<Greeter>()?.address(), "port 3000");
    Ok(())
}
```

Without macros, the derive is one call for each field:

```rust
use pravel_config::{ConfigService, EnvReader, FromEnv, Secret};

/// The settings.
struct ShopConfig {
    jwt_secret: Secret<String>,
    port: u16,
}

impl FromEnv for ShopConfig {
    /// Reads every field first, so that one error lists every problem.
    fn from_env(env: &mut EnvReader<'_>) -> Option<Self> {
        let jwt_secret = env.required("JWT_SECRET");
        let port = env.or("PORT", 3000);
        Some(Self { jwt_secret: jwt_secret?, port: port? })
    }
}

/// Reads the struct from a fixed set of variables.
fn main() {
    let settings = ConfigService::from_vars([("JWT_SECRET", "s3cret")]);
    let config: ShopConfig = settings.read().unwrap();
    assert_eq!((config.jwt_secret.expose().as_str(), config.port), ("s3cret", 3000));
}
```

## Options

On a field:

| Written | Meaning |
|---|---|
| nothing | The variable is the field name in upper case. It must be set, unless the type is `Option<T>` |
| `#[env("NAME")]` | Another variable |
| `#[env(default = "text")]` | Decoded like the text of a variable |
| `#[env(default = 5)]` | The value itself |
| `#[env(nested)]` | Another struct with `#[derive(FromEnv)]` |
| `#[env(prefix = "SHOP_")]` on the struct | Put before the names taken from fields |

A `bool` is `true`, `false`, `1` or `0`. A list is split at commas. `Secret<T>` keeps a value out of `Debug` and of errors; `expose()` is the one way to it.

A struct that also derives [`Validate`](https://github.com/praveldev/validation) is checked after it is read, and each broken rule is a problem like the others. For rules on a `Secret`, turn on the feature `validation` of `pravel-config`.

`ConfigModule` alone provides `ConfigService`, with `get`, `get_or` and `get_or_throw` for one variable and `read` for a struct. `ConfigFeature<T>` provides `T`. To change what is read, write the options of `forRoot` as a marker type:

```rust
use pravel::prelude::*;
use pravel_config::{ConfigModule, ConfigModuleOptions, FromEnv};

/// What the start checks.
#[derive(FromEnv)]
pub struct Required {
    /// `DATABASE_URL`
    pub database_url: String,
}

/// The options of `ConfigModule.forRoot`.
pub struct Files;

impl ModuleOptions for Files {
    type Options = ConfigModuleOptions;
    type Imports = ();

    /// Reads two files, and checks `Required` with the rest.
    async fn create((): ()) -> Result<ConfigModuleOptions> {
        Ok(ConfigModuleOptions::new().env_file_path([".env.local", ".env"]).check::<Required>())
    }
}

/// The application.
#[module(imports = [ConfigModule<Files>])]
pub struct AppModule;

/// Never called: it would read the files of the folder it runs in.
fn main() {}
```

| NestJS | pravel |
|---|---|
| `envFilePath` | `env_file_path([..])`; the first file that has a variable wins |
| `ignoreEnvFile` | `ignore_env_file(true)` |
| `validate`, `validationSchema` | `check::<T>()`, and `#[derive(Validate)]` on `T` |

## Differences from NestJS

- A variable of the environment wins over the files. A file that does not exist is skipped, and one with a syntax error stops the start.
- The settings are types. A missing variable is an error at the start that lists every problem, and never a value.
- `process.env` is not changed: a library that reads the environment itself does not see the variables of `.env`.
- `$VAR` in a file is not expanded (`expandVariables`).
- There is no `isGlobal`: import the module where the settings are used. It is created once.

## Not supported yet

`load` with functions of your own, `expandVariables`, `cache`, reloading a file, and `ConfigService.get` with a dotted path into a nested object.

## For AI assistants

[skills/pravel-config](skills/pravel-config/SKILL.md) is an agent skill: one file with what an assistant needs to use this crate. Copy the folder to `.claude/skills/` of your project, or to the place where your tool looks for skills. Its Rust blocks run as tests. [AGENTS.md](AGENTS.md) is for assistants that work on this repository.

## Contributing

Issues and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md) and the [code of conduct](CODE_OF_CONDUCT.md). Report a vulnerability in private, as [SECURITY.md](SECURITY.md) describes. What changed is in the [changelog](CHANGELOG.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in `pravel-config` by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
