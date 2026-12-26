//! Messages written by hand, each as the derive of grost will have to write it from its description.
//!
//! The crate stands where a user's crate stands: it owns the types and the [`Scope`], and not the
//! traits. Each message is a file of its own, and all files have one form. So a line that one message
//! alone needs is a question to the derive.
//!
//! A function that takes a shape apart names every field in one pattern, and has to use each. So a
//! field that is left out of what is written, kept or merged does not compile.
#![deny(unsafe_code)]

use grost_proto::alloc::Allocator;
use packvec::{Bytes, Utf8Bytes};
use vitrina::Nullness;

pub mod bookmark;
pub mod comment;
pub mod event;
pub mod fill;
pub mod orders_args;
pub mod page;
pub mod patch;
pub mod price;
pub mod sample;
pub mod scalars;
pub mod sheet;
pub mod thread;
pub mod trade;
pub mod tree;
mod url;
pub mod user;

pub use url::Url;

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
  i64,
  String,
  Vec<Option<String>>,
  Url,
  orders_args::OrdersArgs,
  price::Price,
  user::User,
  &str,
  &user::User,
);

impl<A: Allocator> Nullness<Scope> for Utf8Bytes<A> {
  type NonNull = Self;
}

impl<A: Allocator> Nullness<Scope> for Bytes<A> {
  type NonNull = Self;
}

impl<A: Allocator> Nullness<Scope> for Vec<Option<Utf8Bytes<A>>, A> {
  type NonNull = Self;
}

impl<A: Allocator> Nullness<Scope> for fill::Fill<A> {
  type NonNull = Self;
}

impl<A: Allocator> Nullness<Scope> for trade::Trade<A> {
  type NonNull = Self;
}

impl<A: Allocator> Nullness<Scope> for bookmark::Bookmark<A> {
  type NonNull = Self;
}

impl<A: Allocator> Nullness<Scope> for patch::Patch<A> {
  type NonNull = Self;
}

impl<T: Nullness<Scope>, A: Allocator> Nullness<Scope> for sheet::Sheet<T, A> {
  type NonNull = Self;
}
