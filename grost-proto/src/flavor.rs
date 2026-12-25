//! What a wire format brings.

use core::fmt::Debug;

use crate::{
  alloc::Allocator,
  codec::{Elements, Encode, Entries, ItemWriter},
  context::{Common, DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, EncodeError},
  marker::Wire,
  numbers::NumberItem,
};

/// One wire format: its reader, its writer, and the layout of each container, once.
///
/// What a leaf looks like is no part of it. Each leaf has codecs of its own for each flavor, under
/// the leaf's [marker](crate::marker).
pub trait Flavor: 'static + Copy + Default + Debug {
  /// What stands in front of a value and says how long it is.
  type WireType: Copy + Eq + Debug;
  /// The settings of a pass over a value.
  type Context: Clone + Debug + Default + AsRef<Common>;
  /// What a decoder reads from.
  type Reader<'de>;
  /// What an encoder writes to.
  type Writer<'b>;
  /// How a list of numbers borrows: a view of the input, or `Vec<E>` in a flavor that has none.
  type NumberList<'a, E: NumberItem + 'a, A: Allocator>;
  /// Where the records of a field stand, when its container comes as one record for each element. A
  /// flavor that has no such thing writes [`Infallible`](core::convert::Infallible).
  type Record<'de>;

  /// The name of the format.
  const NAME: &'static str;
  /// The wire type of a list that is one value.
  const LIST: Self::WireType;
  /// The wire type of a map that is one value.
  const MAP: Self::WireType;

  /// A reader of the whole `input`.
  fn reader(input: &[u8]) -> Self::Reader<'_>;

  /// Where the reader stands in the whole input. Code that knows no flavor puts it into an error.
  fn offset(r: &Self::Reader<'_>) -> usize;

  /// How many bytes the slot of a null element takes. `M` is the element's marker without its null,
  /// and gives the width.
  fn null_len<M: Wire<Self>>() -> usize;

  /// Writes the slot of a null element.
  ///
  /// # Errors
  ///
  /// Those of the writer.
  fn write_null<M: Wire<Self>>(out: &mut Self::Writer<'_>) -> Result<(), EncodeError>;

  /// How many bytes [`write_list`](Self::write_list) writes.
  fn list_len<'e, M, E, W, I>(items: I, how: &W, cx: &mut SizeCx<'_, Self>) -> usize
  where
    M: Wire<Self>,
    E: ?Sized + 'e,
    W: ItemWriter<Self, M, E>,
    I: Iterator<Item = &'e E> + Clone;

  /// Writes a list as one value. `M` is the marker of an element, and `how` writes each one.
  ///
  /// # Errors
  ///
  /// Those of the writer and of `how`, and [`SizeMismatch`](EncodeError::SizeMismatch) when the
  /// items are others than they were a moment ago.
  fn write_list<'e, M, E, W, I>(
    items: I,
    how: &W,
    out: &mut Self::Writer<'_>,
    cx: &mut WriteCx<'_, Self>,
  ) -> Result<(), EncodeError>
  where
    M: Wire<Self>,
    E: ?Sized + 'e,
    W: ItemWriter<Self, M, E>,
    I: Iterator<Item = &'e E> + Clone;

  /// Reads a list that is one value, and gives each element to `sink`.
  ///
  /// # Errors
  ///
  /// Those of `sink`, and one for each rule of the layout that the input breaks.
  fn read_list<'de, M, S, A>(
    r: &mut Self::Reader<'de>,
    sink: &mut S,
    cx: &mut DecodeCx<'_, Self, A>,
  ) -> Result<(), DecodeError>
  where
    M: Wire<Self>,
    S: Elements<'de, Self, A>;

  /// How many bytes [`write_map`](Self::write_map) writes.
  fn map_len<'e, KM, VM, K, V, W, I>(entries: I, how: &W, cx: &mut SizeCx<'_, Self>) -> usize
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    K: Encode<Self, KM> + 'e,
    V: 'e,
    W: ItemWriter<Self, VM, V>,
    I: Iterator<Item = (&'e K, &'e V)> + Clone;

  /// Writes a map as one value. `KM` and `VM` are the markers of a key and of a value. A key is
  /// written whole, and `how` writes each value.
  ///
  /// # Errors
  ///
  /// Those of the writer, of the keys and of `how`, and
  /// [`SizeMismatch`](EncodeError::SizeMismatch) when the entries are others than they were a moment
  /// ago.
  fn write_map<'e, KM, VM, K, V, W, I>(
    entries: I,
    how: &W,
    out: &mut Self::Writer<'_>,
    cx: &mut WriteCx<'_, Self>,
  ) -> Result<(), EncodeError>
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    K: Encode<Self, KM> + 'e,
    V: 'e,
    W: ItemWriter<Self, VM, V>,
    I: Iterator<Item = (&'e K, &'e V)> + Clone;

  /// Reads a map that is one value, and gives each entry to `sink`.
  ///
  /// # Errors
  ///
  /// Those of `sink`, and one for each rule of the layout that the input breaks.
  fn read_map<'de, KM, VM, S, A>(
    r: &mut Self::Reader<'de>,
    sink: &mut S,
    cx: &mut DecodeCx<'_, Self, A>,
  ) -> Result<(), DecodeError>
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    S: Entries<'de, Self, A>;
}
