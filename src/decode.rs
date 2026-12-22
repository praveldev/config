//! Decoding the text of a variable into the type a field asks for (CF-6, CF-10).
//!
//! The decoder is a serde `Deserializer` over one string. Its errors name a reason and never the value: the
//! texts that serde builds around a value (`invalid_type`, `invalid_value`) are replaced by fixed ones.

use std::fmt;

use serde::{
    Deserializer,
    de::{self, DeserializeOwned, DeserializeSeed, EnumAccess, SeqAccess, VariantAccess, Visitor},
};

use crate::secret::SECRET_NAME;

/// Why a text does not fit a type. Written after the name of the variable.
#[derive(Debug)]
pub(crate) enum Reason {
    /// There is no variable.
    NotSet,
    /// An integer type with its bounds.
    Whole { min: String, max: String },
    /// A floating point number.
    Number,
    /// A `bool`.
    Bool,
    /// A single character was expected.
    Character,
    /// The variants of a unit enum.
    OneOf(&'static [&'static str]),
    /// A tuple or an array of another length.
    Length,
    /// A struct or a map.
    Group,
    /// Text from the type itself. Shown only when it does not contain the value.
    Custom(String),
    /// The reason is withheld.
    NotValid,
}

impl fmt::Display for Reason {
    /// Writes what follows the name: `must be a number`, `is not set`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSet => f.write_str("is not set"),
            Self::Whole { min, max } => write!(f, "must be a whole number from {min} to {max}"),
            Self::Number => f.write_str("must be a number"),
            Self::Bool => f.write_str("must be `true` or `false`"),
            Self::Character => f.write_str("must be one character"),
            Self::OneOf(names) => {
                f.write_str("must be one of ")?;
                for (index, name) in names.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "`{name}`")?;
                }
                Ok(())
            }
            Self::Length => f.write_str("has the wrong number of items"),
            Self::Group => f.write_str("is a group of settings: read it with `#[env(nested)]`"),
            Self::Custom(text) => write!(f, "is not valid: {text}"),
            Self::NotValid => f.write_str("is not valid"),
        }
    }
}

impl fmt::Display for DecodeError {
    /// Writes the reason.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The error of the decoder: a [`Reason`], which serde needs to be an `Error`.
#[derive(Debug)]
pub(crate) struct DecodeError(Reason);

impl std::error::Error for DecodeError {}

impl DecodeError {
    /// Withholds the text of the type, for the content of a `Secret`.
    fn hide(self) -> Self {
        match self.0 {
            Reason::Custom(_) => Self(Reason::NotValid),
            other => Self(other),
        }
    }
}

impl de::Error for DecodeError {
    /// Keeps the text of the type. It is checked against the value before it is shown.
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self(Reason::Custom(message.to_string()))
    }

    /// Withholds the text of serde, which has the value in it.
    fn invalid_type(_unexpected: de::Unexpected<'_>, _expected: &dyn de::Expected) -> Self {
        Self(Reason::NotValid)
    }

    /// Withholds the text of serde, which has the value in it.
    fn invalid_value(_unexpected: de::Unexpected<'_>, _expected: &dyn de::Expected) -> Self {
        Self(Reason::NotValid)
    }

    /// Reports a tuple of another length.
    fn invalid_length(_len: usize, _expected: &dyn de::Expected) -> Self {
        Self(Reason::Length)
    }

    /// Lists the variants and withholds the text.
    fn unknown_variant(_variant: &str, expected: &'static [&'static str]) -> Self {
        if expected.is_empty() {
            Self(Reason::NotValid)
        } else {
            Self(Reason::OneOf(expected))
        }
    }
}

/// Parses an integer, with the bounds of its type in the error.
macro_rules! whole {
    ($method:ident, $visit:ident, $ty:ty) => {
        /// Reads the text as a whole number.
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
            match self.text.parse::<$ty>() {
                Ok(number) => visitor.$visit(number),
                Err(_) => Err(DecodeError(Reason::Whole {
                    min: <$ty>::MIN.to_string(),
                    max: <$ty>::MAX.to_string(),
                })),
            }
        }
    };
}

/// A deserializer over the text of one variable.
struct Text<'a> {
    text: &'a str,
}

impl<'de> Deserializer<'de> for Text<'_> {
    type Error = DecodeError;

    /// Reads the text as it is.
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        visitor.visit_str(self.text)
    }

    /// Reads `true`, `false`, `1` or `0`.
    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        match self.text {
            "true" | "1" => visitor.visit_bool(true),
            "false" | "0" => visitor.visit_bool(false),
            _ => Err(DecodeError(Reason::Bool)),
        }
    }

    whole!(deserialize_i8, visit_i8, i8);
    whole!(deserialize_i16, visit_i16, i16);
    whole!(deserialize_i32, visit_i32, i32);
    whole!(deserialize_i64, visit_i64, i64);
    whole!(deserialize_i128, visit_i128, i128);
    whole!(deserialize_u8, visit_u8, u8);
    whole!(deserialize_u16, visit_u16, u16);
    whole!(deserialize_u32, visit_u32, u32);
    whole!(deserialize_u64, visit_u64, u64);
    whole!(deserialize_u128, visit_u128, u128);

    /// Reads a floating point number.
    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        match self.text.parse::<f32>() {
            Ok(number) => visitor.visit_f32(number),
            Err(_) => Err(DecodeError(Reason::Number)),
        }
    }

    /// Reads a floating point number.
    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        match self.text.parse::<f64>() {
            Ok(number) => visitor.visit_f64(number),
            Err(_) => Err(DecodeError(Reason::Number)),
        }
    }

    /// Reads a text of exactly one character.
    fn deserialize_char<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        let mut chars = self.text.chars();
        match (chars.next(), chars.next()) {
            (Some(character), None) => visitor.visit_char(character),
            _ => Err(DecodeError(Reason::Character)),
        }
    }

    /// Reads the text as it is.
    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        visitor.visit_str(self.text)
    }

    /// Reads the text as it is.
    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        visitor.visit_str(self.text)
    }

    /// Reads the bytes of the text.
    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        visitor.visit_bytes(self.text.as_bytes())
    }

    /// Reads the bytes of the text.
    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        visitor.visit_bytes(self.text.as_bytes())
    }

    /// A variable that is set is `Some`, also when it is empty (CF-7).
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        visitor.visit_some(self)
    }

    /// Accepts the empty text only.
    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        if self.text.is_empty() {
            visitor.visit_unit()
        } else {
            Err(DecodeError(Reason::NotValid))
        }
    }

    /// Reads as a unit.
    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        self.deserialize_unit(visitor)
    }

    /// Reads the content. For a `Secret`, the text of the type's own errors is withheld.
    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        let read = visitor.visit_newtype_struct(self);
        if name == SECRET_NAME {
            read.map_err(DecodeError::hide)
        } else {
            read
        }
    }

    /// Splits at commas and trims the items. Empty text is an empty list.
    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        let items: Vec<&str> = if self.text.is_empty() {
            Vec::new()
        } else {
            self.text.split(',').map(str::trim).collect()
        };
        visitor.visit_seq(Items {
            items: items.into_iter(),
        })
    }

    /// Reads as a list.
    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        self.deserialize_seq(visitor)
    }

    /// Reads as a list.
    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        self.deserialize_seq(visitor)
    }

    /// A map is a group of settings, which the derive reads field by field.
    fn deserialize_map<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, DecodeError> {
        Err(DecodeError(Reason::Group))
    }

    /// A struct is a group of settings, which the derive reads field by field.
    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _fields: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, DecodeError> {
        Err(DecodeError(Reason::Group))
    }

    /// Reads a unit variant by its serde name.
    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        visitor.visit_enum(UnitVariant { text: self.text })
    }

    /// Reads the text as it is.
    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        visitor.visit_str(self.text)
    }

    /// Skips the text.
    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        visitor.visit_unit()
    }
}

/// The items of a list variable.
struct Items<'a> {
    items: std::vec::IntoIter<&'a str>,
}

impl<'de> SeqAccess<'de> for Items<'_> {
    type Error = DecodeError;

    /// Decodes the next item like a variable of its own.
    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, DecodeError> {
        match self.items.next() {
            Some(text) => seed.deserialize(Text { text }).map(Some),
            None => Ok(None),
        }
    }

    /// Returns the number of items left.
    fn size_hint(&self) -> Option<usize> {
        Some(self.items.len())
    }
}

/// A unit variant of an enum, chosen by the text.
struct UnitVariant<'a> {
    text: &'a str,
}

impl<'de> EnumAccess<'de> for UnitVariant<'_> {
    type Error = DecodeError;
    type Variant = Unit;

    /// Chooses the variant by the text.
    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, Unit), DecodeError> {
        let name = de::value::StrDeserializer::<DecodeError>::new(self.text);
        seed.deserialize(name).map(|value| (value, Unit))
    }
}

/// The content of a unit variant: nothing.
struct Unit;

impl<'de> VariantAccess<'de> for Unit {
    type Error = DecodeError;

    /// A unit variant has no content.
    fn unit_variant(self) -> Result<(), DecodeError> {
        Ok(())
    }

    /// A variable cannot hold the content of a variant.
    fn newtype_variant_seed<T: DeserializeSeed<'de>>(
        self,
        _seed: T,
    ) -> Result<T::Value, DecodeError> {
        Err(DecodeError(Reason::NotValid))
    }

    /// A variable cannot hold the content of a variant.
    fn tuple_variant<V: Visitor<'de>>(
        self,
        _len: usize,
        _visitor: V,
    ) -> Result<V::Value, DecodeError> {
        Err(DecodeError(Reason::NotValid))
    }

    /// A variable cannot hold the content of a variant.
    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, DecodeError> {
        Err(DecodeError(Reason::NotValid))
    }
}

/// What a type makes of a variable that is not set: `Option` gives `None`, anything else fails.
struct Absent;

impl<'de> Deserializer<'de> for Absent {
    type Error = DecodeError;

    /// A type that is not an `Option` needs the variable.
    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, DecodeError> {
        Err(DecodeError(Reason::NotSet))
    }

    /// An `Option` is `None`.
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        visitor.visit_none()
    }

    /// A newtype around an `Option` is `None` too.
    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        visitor.visit_newtype_struct(self)
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf unit
        unit_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}

/// Decodes `text`, the value of the variable `name`. Fails with the problem to report, which has no value in it.
pub(crate) fn decode<T: DeserializeOwned>(name: &str, text: &str) -> Result<T, String> {
    T::deserialize(Text { text }).map_err(|error| describe(name, error, text))
}

/// Returns what `T` makes of a variable that is not set, or `None` when it needs one.
pub(crate) fn absent<T: DeserializeOwned>() -> Option<T> {
    T::deserialize(Absent).ok()
}

/// Writes the problem of a variable. The text of the type is shown only when it does not contain the value.
fn describe(name: &str, error: DecodeError, text: &str) -> String {
    let reason = match error.0 {
        Reason::Custom(message) if leaks(&message, text) => Reason::NotValid,
        other => other,
    };
    format!("{name} {reason}")
}

/// Tells whether a message contains the value, or one of the items of a list. A type may quote the value as
/// `{:?}` does or change its case, so those forms count too. When in doubt the message is withheld.
fn leaks(message: &str, text: &str) -> bool {
    let message = message.to_lowercase();
    std::iter::once(text)
        .chain(text.split(',').map(str::trim))
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .any(|part| {
            let quoted = format!("{part:?}");
            message.contains(&part) || message.contains(quoted.trim_matches('"'))
        })
}
