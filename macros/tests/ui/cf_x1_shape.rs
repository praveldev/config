//! CF-X1: the derive on something else than a struct with named fields and without generics.

use pravel_config::FromEnv;

#[derive(FromEnv)]
enum Mode {
    Fast,
}

#[derive(FromEnv)]
struct Port(u16);

#[derive(FromEnv)]
struct Generic<T> {
    value: T,
}

/// Never runs.
fn main() {}
