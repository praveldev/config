//! A value that stays out of logs and errors.

use std::{fmt, marker::PhantomData};

use serde::{Deserialize, Deserializer, de::Visitor};

/// The name `Secret` gives to its newtype, so that the decoder of this crate can tell it and withhold the texts of
/// the errors of its content. No other crate reads it.
pub(crate) const SECRET_NAME: &str = "$pravel::Secret";

/// A value that does not appear in `Debug` or in an error. It has no `Display` and no `Serialize`.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret<T>(T);

impl<T> Secret<T> {
    /// Hides a value.
    pub fn new(value: T) -> Self {
        Self(value)
    }

    /// Returns the value. The one way to it, so that its uses are easy to find.
    pub fn expose(&self) -> &T {
        &self.0
    }
}

impl<T> fmt::Debug for Secret<T> {
    /// Writes `***`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

/// Lets the text rules of `pravel-validation` check a secret, such as `#[min_length(32)]`. Their messages name the
/// property and never the value. A function given to `validate_by` receives the `Secret` and calls `expose`.
#[cfg(feature = "validation")]
impl<T: pravel_validation::AsText> pravel_validation::AsText for Secret<T> {
    /// Returns the text of the hidden value.
    fn as_text(&self) -> Option<&str> {
        self.0.as_text()
    }
}

/// Reads the content of a [`Secret`] through its newtype.
struct SecretVisitor<T>(PhantomData<fn() -> T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for SecretVisitor<T> {
    type Value = Secret<T>;

    /// Says what is expected.
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a secret value")
    }

    /// Reads the content with its own `Deserialize`.
    fn visit_newtype_struct<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Self::Value, D::Error> {
        T::deserialize(deserializer).map(Secret)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Secret<T> {
    /// Reads the content as a newtype named `SECRET_NAME`, which the decoder of the settings recognises.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_newtype_struct(SECRET_NAME, SecretVisitor(PhantomData))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Debug` shows `***`, also inside another type.
    #[test]
    fn debug_hides_the_value() {
        let secret = Secret::new("hunter2".to_owned());
        assert_eq!(format!("{secret:?}"), "***");
        assert_eq!(format!("{:?}", Some(&secret)), "Some(***)");
        assert_eq!(secret.expose(), "hunter2");
    }

    /// With the feature `validation`, a text rule checks a secret and its message has no value in it.
    #[cfg(feature = "validation")]
    #[test]
    fn a_text_rule_checks_a_secret() {
        let secret = Secret::new("hunter2".to_owned());
        let mut rules = pravel_validation::Rules::new();
        rules.property("jwt_secret", &secret).min_length(32);
        rules
            .property("optional", &None::<Secret<String>>)
            .min_length(32);
        let messages = rules.finish();
        assert_eq!(messages.len(), 1, "{messages:?}");
        assert!(messages[0].starts_with("jwt_secret "), "{messages:?}");
        assert!(!messages[0].contains("hunter2"), "{messages:?}");
    }
}
