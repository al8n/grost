//! Messages written by hand, each as the derive of grost will have to write it from its description.
//!
//! The crate stands where a user's crate stands: it owns the types and the [`Scope`], and not the
//! traits. Each message is a file of its own, and all files have one form. So a line that one message
//! alone needs is a question to the derive.
//!
//! A function that takes a shape apart names every field in one pattern, and has to use each. So a
//! field that is left out of what is written, kept or merged does not compile.
#![deny(unsafe_code)]

use packvec::Utf8Bytes;
use vitrina::Nullness;

pub mod comment;
pub mod event;
pub mod page;
pub mod sample;
pub mod scalars;
pub mod thread;
pub mod tree;
pub mod user;

#[cfg(doctest)]
mod refusals;
#[cfg(test)]
mod tests;

/// The scope of the schema. It has no values.
pub enum Scope {}

/// `T!`: `T` without its null.
pub type NonNull<T> = <T as Nullness<Scope>>::NonNull;

/// Says of a type that fills a type parameter that it has no null.
macro_rules! never_null {
  ($($ty:ty),* $(,)?) => {$(
    impl Nullness<Scope> for $ty {
      type NonNull = Self;
    }
  )*};
}
never_null!(
  u32,
  Utf8Bytes,
  Vec<Option<Utf8Bytes>>,
  String,
  Vec<Option<String>>,
  user::User,
  &str,
  &user::User,
);
