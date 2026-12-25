//! groto, the binary format.

pub mod encoding;
mod entry;
#[doc(hidden)]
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
#[doc(hidden)]
pub mod stream;

use core::marker::PhantomData;

use crate::shape::Encodable;

pub use entry::read_entry;
pub use flavor::{Context, Groto, Record};
pub use key::{Key, MAX_TAG, NULL, NULL_ELEMENT, WireType, identifier};
#[cfg(any(feature = "std", feature = "alloc"))]
pub use message::to_vec;
pub use message::{
  Body, DecodeBody, PartialBody, PartialDecodeBody, Pass, Projection, Whole, WriteFields, append,
  append_in, decode, decode_in, encode, encode_in, encode_to, encode_to_in, encoded_len,
  partial_decode, partial_decode_in,
};
pub use out::Out;
pub use reader::Reader;

/// How a type is written behind an identifier of its own.
#[doc(hidden)]
pub type SingleOf<T> = <T as Encodable<Groto>>::Single;
/// How it is written at a field, without its null.
#[doc(hidden)]
pub type ValueOf<T> = <T as Encodable<Groto>>::Value;

/// What a borrowed message keeps beside its fields: the lifetime of its input.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Meta<'a>(PhantomData<&'a [u8]>);

impl Meta<'_> {
  /// Of a message that was just read.
  #[inline]
  pub const fn new() -> Self {
    Self(PhantomData)
  }
}

/// What the code of [`enum_leaf!`](crate::enum_leaf) calls. It is no interface of its own.
#[doc(hidden)]
pub mod __private {
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub use std::vec::Vec;

  pub use super::leaf::{enum_decode, enum_encode, enum_encoded_len};
}
