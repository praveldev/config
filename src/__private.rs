//! Names that `#[derive(FromEnv)]` writes. Not part of the API.

use pravel::Validate;

use crate::reader::EnvReader;

/// Finds out whether a struct is `Validate`. Use it through a reference, which is how the derive calls it:
/// `(&ValidateProbe(&settings)).__pravel_validate(env)`. The rules run when the struct has them, and nothing
/// happens otherwise.
pub struct ValidateProbe<'a, T: ?Sized>(pub &'a T);

/// Chosen for a struct that is `Validate`.
pub trait DetectValidate {
    /// Validates the struct and notes each message as a problem of the settings (CF-9).
    fn __pravel_validate(&self, env: &mut EnvReader<'_>);
}

impl<T: Validate + ?Sized> DetectValidate for ValidateProbe<'_, T> {
    /// Validates the struct and notes each message as a problem.
    fn __pravel_validate(&self, env: &mut EnvReader<'_>) {
        for message in self.0.validate() {
            env.problem(message);
        }
    }
}

/// Chosen for any other struct, which one more reference puts behind the one above.
pub trait SkipValidate {
    /// Does nothing.
    fn __pravel_validate(&self, env: &mut EnvReader<'_>);
}

impl<T: ?Sized> SkipValidate for &ValidateProbe<'_, T> {
    /// Does nothing.
    fn __pravel_validate(&self, _env: &mut EnvReader<'_>) {}
}
