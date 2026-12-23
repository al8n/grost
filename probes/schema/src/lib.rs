//! The crate that holds a tree of generated types, with the scope of that tree and the code that a
//! generator would write for it.
//!
//! A probe: nothing in it ships.
pub mod comment;
pub mod event;
pub mod options;
pub mod page;
pub mod page_groto;
pub mod page_json;
pub mod refusals;
pub mod ring;
#[cfg(test)]
mod tests;
pub mod tree;
pub mod user;

use std::{
  collections::{BTreeMap, BTreeSet},
  rc::Rc,
  sync::Arc,
};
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
// `Box` is transparent to the orphan rule, so each type inside it has an impl of its own. `Rc` and
// `Arc` are not.
impl<A> Nullness<Scope> for Rc<A> {
  type NonNull = Self;
}
impl<A> Nullness<Scope> for Arc<A> {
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
impl Nullness<Scope> for comment::Comment {
  type NonNull = Self;
}
impl<T: Nullness<Scope>> Nullness<Scope> for page::Page<T> {
  type NonNull = Self;
}
// A reference is transparent too, so each type behind one has an impl of its own.
impl Nullness<Scope> for &str {
  type NonNull = Self;
}
impl Nullness<Scope> for &comment::Comment {
  type NonNull = Self;
}
impl<T: Nullness<Scope>> Nullness<Scope> for &page::Page<T> {
  type NonNull = Self;
}
impl Nullness<Scope> for event::Event<'_, '_> {
  type NonNull = Self;
}
/// `T!`
pub type NonNull<T> = <T as Nullness<Scope>>::NonNull;
