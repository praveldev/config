//! CF-X5: fields whose type cannot be read, is no group, or does not fit the default.

use pravel_config::FromEnv;

/// Has no `Deserialize`.
struct Plain;

#[derive(FromEnv)]
struct Config {
    plain: Plain,
    #[env(nested)]
    group: Plain,
    #[env(default = 70_000_000_000_i64)]
    port: u16,
}

/// Never runs.
fn main() {}
