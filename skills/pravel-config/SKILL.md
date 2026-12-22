---
name: pravel-config
description: "Typed settings from .env files and environment variables for pravel (Rust), the counterpart of @nestjs/config. Use for ConfigModule, ConfigService, process.env, envFilePath, config validation, secrets such as DATABASE_URL or JWT_SECRET."
---

# pravel-config

## Install

```toml
pravel-config = { git = "https://github.com/praveldev/config" }
```

Or `pravel add pravel-config`. Testing also needs `pravel-testing`.

| Feature | Default | Adds |
|---|---|---|
| `validation` | no | text rules such as `#[min_length(32)]` on `Secret<T>` (uses `pravel-validation`) |

## Minimal example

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
    /// Takes the settings.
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

## Common tasks

Field attributes of `#[derive(FromEnv)]`:

| Written | Meaning |
|---|---|
| nothing | variable = field name in upper case; required unless `Option<T>` |
| `#[env("NAME")]` | another variable |
| `#[env(default = "text")]` | default, decoded like a variable |
| `#[env(default = 5)]` | default value itself |
| `#[env("NAME", default = 5)]` | both |
| `#[env(nested)]` | another `FromEnv` struct |
| `#[env(prefix = "SHOP_")]` on the struct | put before names taken from fields |

One variable without a struct: import `ConfigModule`, inject `ConfigService`:

| Task | Code |
|---|---|
| Optional (`get`) | `config.get::<String>("NAME")?` gives `Option<String>` |
| With default | `config.get_or("PORT", 3000)?` |
| Required (`getOrThrow`) | `config.get_or_throw::<String>("NAME")?` |
| Whole struct | `config.read::<ShopConfig>()?` |
| Value of a secret | `secret.expose()` |

Change what is read (`forRoot`):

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

- `ignore_env_file(true)` reads the environment only.
- A typed struct with these options: `ConfigFeature<ShopConfig, Files>`.

## Rules that are easy to get wrong

- Keep secrets in `Secret<T>`: it has no `Display` or `Serialize` and `Debug` writes `***`. Never log the result of `expose()`.
- Environment variables win over files. Among files, the first that has a variable wins. Default file: `.env` in the working directory.
- A missing file is skipped; a syntax error stops the start.
- `process.env` equivalent is not changed: `std::env::var` does not see `.env` values.
- `$VAR` in a file is not expanded.
- A `bool` is `true`, `false`, `1` or `0`. A list is split at commas and items are trimmed.
- A unit enum needs `serde::Deserialize` and is read by its serde variant name.
- The prefix of an outer struct does not apply to a nested struct; give the nested one its own.
- `ConfigFeature<T>` is `ConfigFeature<T, DefaultConfig>`: to use your options, name the marker in every import.
- A struct that implements `Validate` is validated after reading; broken rules are listed with the other problems.
- There is no `isGlobal`: import the module where the settings are used.

## Testing

Override `ConfigService` with `ConfigService::from_vars(..)`, as in the example; then no file or environment variable is read. You can also override the struct itself:

```text
.override_provider::<ShopConfig>().use_value(Arc::new(ShopConfig { .. }))
```

Without a module: `ConfigService::from_vars([("K", "v")]).read::<ShopConfig>()`.

## Do not

| NestJS habit | Write instead |
|---|---|
| `configService.get<number>('PORT')` everywhere | a `FromEnv` struct injected through `ConfigFeature<T>` |
| `registerAs` with `@Inject(config.KEY)` | `ConfigFeature<T>` and `fn constructor(config: T);` |
| `validationSchema`, `validate` | `check::<T>()` and `#[derive(Validate)]` on `T` |
| `process.env.X` | `ConfigService` or the typed struct |
| `get('database.host')` | a `#[env(nested)]` struct |

Not supported: `load` functions, `expandVariables`, `cache`, reloading a file, dotted paths in `get`.
