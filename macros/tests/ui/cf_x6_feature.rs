//! CF-X6: `ConfigFeature` of a struct without the derive.

use pravel_config::FromEnv;

use pravel::prelude::*;
use pravel_config::ConfigFeature;

/// Has no derive.
struct Config;

#[derive(FromEnv)]
struct Other {}

#[module(imports = [ConfigFeature<Config>, ConfigFeature<Other>])]
struct AppModule;

/// Never runs.
fn main() {}
