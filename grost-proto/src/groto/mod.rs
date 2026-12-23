//! groto, the binary format.

pub mod encoding;
mod entry;
pub mod field;
mod flavor;
mod key;
mod leaf;
mod map;
mod message;
mod numbers;
mod out;
mod reader;
pub mod selector;
pub mod stream;

pub use entry::read_entry;
pub use flavor::{Context, Groto, Record};
#[cfg(any(feature = "std", feature = "alloc"))]
pub use message::to_vec;
pub use message::{
  Body, DecodeBody, PartialBody, PartialDecodeBody, Projection, append, decode, encode, encode_to,
  encoded_len, partial_decode,
};

/// What the code of [`enum_leaf!`](crate::enum_leaf) calls. It is no interface of its own.
#[doc(hidden)]
pub mod __private {
  pub use super::leaf::{enum_decode, enum_encode, enum_encoded_len};
}
pub use key::{Key, MAX_TAG, NULL, NULL_ELEMENT, WireType, identifier};
pub use out::Out;
pub use reader::Reader;
