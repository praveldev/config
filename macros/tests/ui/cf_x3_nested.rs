//! CF-X3: a group with a name or a default.

use pravel_config::FromEnv;

#[derive(FromEnv)]
struct Database {
    url: String,
}

#[derive(FromEnv)]
struct Config {
    #[env("DATABASE", nested)]
    named: Database,
    #[env(nested, default = 1)]
    defaulted: Database,
    #[env(nested, nested)]
    repeated: Database,
}

/// Never runs.
fn main() {}
