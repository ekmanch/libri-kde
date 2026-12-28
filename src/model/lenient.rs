//! How `library.json` forgives a file another program wrote, as the phone
//! does (its `library_codec.dart`): `null` is a missing key, and `8.0` is
//! the whole number 8. Anything else that does not fit is an error, never
//! changed silently. The cases are in `assets/fixtures/library_edges.json`.

use std::fmt;

use serde::de::{Error, Visitor};
use serde::{Deserialize, Deserializer};

/// A field with a default: `null` gives the default, as a missing key does.
pub fn or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

/// A whole number the file must have.
pub fn whole<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: TryFrom<i64>,
{
    fit(Whole::deserialize(deserializer)?)
}

/// A whole number, `null` for none.
pub fn maybe_whole<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: TryFrom<i64>,
{
    Option::<Whole>::deserialize(deserializer)?
        .map(fit)
        .transpose()
}

/// A rating from 1 to 10, `null` for none.
pub fn rating<'de, D>(deserializer: D) -> Result<Option<u8>, D::Error>
where
    D: Deserializer<'de>,
{
    match Option::<Whole>::deserialize(deserializer)? {
        None => Ok(None),
        Some(Whole(rating @ 1..=10)) => Ok(Some(rating as u8)),
        Some(Whole(other)) => Err(Error::custom(format!("not a rating from 1 to 10: {other}"))),
    }
}

fn fit<T: TryFrom<i64>, E: Error>(Whole(number): Whole) -> Result<T, E> {
    T::try_from(number).map_err(|_| E::custom(format!("not a number it can hold: {number}")))
}

struct Whole(i64);

impl<'de> Deserialize<'de> for Whole {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct WholeVisitor;

        impl Visitor<'_> for WholeVisitor {
            type Value = Whole;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a whole number")
            }

            fn visit_i64<E: Error>(self, number: i64) -> Result<Whole, E> {
                Ok(Whole(number))
            }

            fn visit_u64<E: Error>(self, number: u64) -> Result<Whole, E> {
                i64::try_from(number).map(Whole).map_err(E::custom)
            }

            fn visit_f64<E: Error>(self, number: f64) -> Result<Whole, E> {
                if number.fract() == 0.0 && number.abs() < 1e15 {
                    Ok(Whole(number as i64))
                } else {
                    Err(E::custom(format!("not a whole number: {number}")))
                }
            }
        }

        deserializer.deserialize_any(WholeVisitor)
    }
}
