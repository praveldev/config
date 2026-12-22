//! CF-X2: options that `#[env]` does not have, on a field and on the struct.

use pravel_config::FromEnv;

#[derive(FromEnv)]
struct Config {
    #[env(name = "PORT")]
    port: u16,
    #[env(default)]
    host: String,
    #[env]
    path: String,
    #[env("A", "B")]
    twice: String,
    #[env("")]
    empty: String,
    #[env(default = 1, default = 2)]
    defaults: u8,
}

#[derive(FromEnv)]
#[env("SHOP_")]
struct Prefixed {
    port: u16,
}

#[derive(FromEnv)]
#[env(prefix = "A_", prefix = "B_")]
struct TwoPrefixes {
    port: u16,
}

/// Never runs.
fn main() {}
