//! CF-X4: two fields with the same variable.

use pravel_config::FromEnv;

#[derive(FromEnv)]
struct Config {
    port: u16,
    #[env("PORT")]
    other: u16,
}

/// Never runs.
fn main() {}
