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
//! - [`type_words`], [`field()`], [`numbers`] and [`places()`] read the words of a type and of a
//!   field, and look at the numbers, for a program that has its own items.
//! - [`generated_names`] and [`name_clash`] say which names an item takes.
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
pub use field::{FieldCx, FieldModel, Flavors, Front, KeptField, field, inline_capacity};
pub use item::{
  EnumModel, InterfaceModel, ItemKind, ItemModel, MessageModel, Repr, TypeCx, TypeOptions,
  UnionModel, numbers, type_words,
};
pub use layer::{Inside, KeyValue, Layer, LeafWord, Options, TypeShape, WireWord};
pub use names::{Clash, Named, generated_names, name_clash};
pub use places::{Carrier, Places, places};
pub use refusal::{Holder, Opened, Place, Refusal, RefusalKind, Takes, TypeWordFault};
pub use rust::parse;
