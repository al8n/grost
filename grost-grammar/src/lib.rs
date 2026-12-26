//! The `#[grost(..)]` attribute grammar.
//!
//! A derive reads these words from Rust tokens, and a schema compiler reads the same words from a
//! directive. Both get a model, or refusals that stand at the author's own positions. The words
//! mean one thing to both, so one crate has the grammar.
//!
//! A derive sees tokens and not types. So this crate refuses only what the words prove wrong, alone
//! or together with a name that grost knows, such as `Vec<T>`. Whether an option fits the real type
//! is for the compiler to say.
//!
//! - [`parse`] reads a derive's input.
//! - A schema compiler has its own items. For each type it calls [`type_words`], then [`field()`]
//!   for each field and for each argument of one. Then it calls [`numbers`] for all the fields
//!   together, and once more for the arguments of each field that has some.
//! - [`generated_names`] and [`name_clash`] say which names an item takes.
//!
//! A word that does not fit its type, such as a list's word on a text, is for the generator to
//! refuse: inside such a word nothing is judged.
//!
//! # What may change
//!
//! Whoever writes code from a model has to know every word that was accepted. So a new word is a
//! breaking release of this crate, and the enums of the models are closed: a case that a generator
//! does not know is an error when it is compiled. The text of a refusal may change in any release.
//! The types of `syn` and `proc-macro2` stand in this interface, and their major versions with them.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod entry;
mod field;
mod item;
mod layer;
mod names;
mod places;
mod refusal;
mod rust;

pub use entry::{Entry, Spanned, Value};
pub use field::{FieldCx, FieldModel, Flavors, KeptField, SkippedField, field, inline_capacity};
pub use item::{
  AllocatorWord, EnumModel, EnumValue, Field, InterfaceModel, ItemKind, ItemModel, MessageModel,
  Repr, TypeCx, TypeOptions, UnionMember, UnionModel, type_words,
};
pub use layer::{Inside, KeyValue, Layer, LeafWord, Options, TypeShape, WireWord};
pub use names::{Clash, Named, generated_names, name_clash};
pub use places::{Numbered, Places, numbers};
pub use refusal::Refusal;
pub use rust::parse;
