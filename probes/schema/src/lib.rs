//! The crate that holds a tree of generated types, with the scope of that tree and the code that a
//! generator would write for it.
//!
//! A probe: nothing in it ships.
pub mod options;
pub mod page;
pub mod page_groto;
pub mod page_json;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use vitrina::Nullness;

/// The scope of the types in this crate. It is local, so this crate may write `Nullness<Scope>` for
/// any type, a foreign one included.
pub enum Scope {}
impl Nullness<Scope> for u32 {
  type NonNull = Self;
}
impl Nullness<Scope> for String {
  type NonNull = Self;
}
impl Nullness<Scope> for Box<u32> {
  type NonNull = Self;
}
impl Nullness<Scope> for Box<Vec<String>> {
  type NonNull = Self;
}
// A leaf of another crate. That crate knows no schema, so it cannot write these.
impl Nullness<Scope> for ids::UserId {
  type NonNull = Self;
}
impl Nullness<Scope> for Box<ids::UserId> {
  type NonNull = Self;
}
impl<A> Nullness<Scope> for Vec<A> {
  type NonNull = Self;
}
impl<K, V> Nullness<Scope> for BTreeMap<K, V> {
  type NonNull = Self;
}
impl<A> Nullness<Scope> for BTreeSet<A> {
  type NonNull = Self;
}
impl<T: Nullness<Scope>> Nullness<Scope> for page::Page<T> {
  type NonNull = Self;
}
/// `T!`
pub type NonNull<T> = <T as Nullness<Scope>>::NonNull;
