//! Markers: empty types that name the types of a schema.
//!
//! A codec is an impl for a Rust type *and* a marker. So one Rust type can have two encodings, as
//! `Vec<u8>` has one as a list of numbers and one as bytes, and an impl for one of them never
//! overlaps with one for the other.
//!
//! No value of a marker is ever needed.

use core::marker::PhantomData;

use crate::{
  codec::PartialEncode,
  context::DecodeCx,
  error::DecodeError,
  flavor::Flavor,
  selector::Selector,
  shape::{Message, Selectable},
};

mod sealed {
  pub trait Sealed {}
}

use sealed::Sealed;

/// A schema type. It is sealed: a user names markers and never writes one.
pub trait Marker: Sealed {
  /// What can be wanted of a value of this type. It is `()` for each leaf.
  type Selector: Selector;
  /// Whether a value may be null.
  const NULLABLE: bool = false;
  /// Whether a second record of a field adds to the first under
  /// [`ProtobufMerge`](crate::context::DuplicateFieldPolicy::ProtobufMerge), as with a list, a set, a
  /// map and a message. Otherwise it takes the place of the first, as with every leaf.
  const MERGES: bool;
}

/// What a map's key and a set's element may be: every leaf but a float. Two such values are equal
/// exactly when their bytes are.
///
/// It looks at the scalar and not at its encoding, so it holds for a flavor of another crate too,
/// whose encodings nobody here knows. No other crate can add to it.
#[diagnostic::on_unimplemented(
  message = "`{Self}` can be neither a map's key nor a set's element",
  note = "a key is a `bool`, an integer, a `char`, an enum, a text, bytes or an opaque value",
  note = "without a label an array of bytes is a list; name `bytes`, `wire = fixed128` (`[u8; 16]`) or `wire = fixed256` (`[u8; 32]`) at the field"
)]
pub trait KeyMarker: Marker {}

/// Compiles for the marker of a key alone. Where a label names the marker of a key or of a set's
/// element, no impl asks for [`KeyMarker`], so generated code calls this in a constant.
pub const fn key<M: KeyMarker>() {}

/// How a flavor writes a schema type.
pub trait Wire<F: Flavor>: Marker {
  /// The wire type behind an identifier. `None` for an encoding that lives only inside a packed
  /// container.
  const WIRE_TYPE: Option<F::WireType>;
  /// The width of an element without a length.
  const FIXED: Option<usize> = None;
  /// The least bytes that an element takes: its width, or 1. It bounds a count that nobody vouches
  /// for.
  const MIN_LEN: usize = match Self::FIXED {
    Some(width) => width,
    None => 1,
  };
  /// Whether its varint is zigzag-coded. A view that keeps the bytes has to know.
  const ZIGZAG: bool = false;
}

/// A leaf's marker: what a borrowed shape holds for it, whatever owned type the field has.
pub trait Leaf<F: Flavor>: Wire<F> + Sized {
  /// What is borrowed from the input, such as `&'a str`.
  type Ref<'a>: PartialEncode<F, Self>
  where
    Self: 'a;

  /// Reads one value. It takes no memory, so it reads under every allocator.
  ///
  /// # Errors
  ///
  /// One for each rule of the encoding that the input breaks.
  fn decode_ref<'a, A>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a;
}

/// The scalar `S` of the schema in the encoding `W`.
///
/// `S` is the schema's type and not the field's: `NonZeroU32` has the marker of `u32`.
pub struct ScalarMarker<S, W>(PhantomData<(S, W)>);

/// A text.
pub struct StringMarker;

/// A string of bytes.
pub struct BytesMarker;

/// The enum `E`.
pub struct EnumMarker<E>(PhantomData<E>);

/// The message `T`. Each of its shapes has this marker, whole and in part, owned and borrowed.
pub struct ObjectMarker<T>(PhantomData<fn() -> T>);

/// A list whose elements are `M`.
pub struct ListMarker<M>(PhantomData<M>);

/// A set whose elements are `M`. It has the bytes of a list.
pub struct SetMarker<M>(PhantomData<M>);

/// A map from `K` to `V`.
pub struct MapMarker<K, V>(PhantomData<(K, V)>);

/// `M`, or null.
pub struct NullMarker<M>(PhantomData<M>);

impl<S, W> Sealed for ScalarMarker<S, W> {}
impl Sealed for StringMarker {}
impl Sealed for BytesMarker {}
impl<E> Sealed for EnumMarker<E> {}
impl<T> Sealed for ObjectMarker<T> {}
impl<M> Sealed for ListMarker<M> {}
impl<M> Sealed for SetMarker<M> {}
impl<K, V> Sealed for MapMarker<K, V> {}
impl<M> Sealed for NullMarker<M> {}

impl<S, W> Marker for ScalarMarker<S, W> {
  type Selector = ();
  const MERGES: bool = false;
}

impl Marker for StringMarker {
  type Selector = ();
  const MERGES: bool = false;
}

impl Marker for BytesMarker {
  type Selector = ();
  const MERGES: bool = false;
}

impl<E> Marker for EnumMarker<E> {
  type Selector = ();
  const MERGES: bool = false;
}

impl<T: Message> Marker for ObjectMarker<T> {
  type Selector = <T as Selectable>::Selector;
  const MERGES: bool = true;
}

impl<M: Marker> Marker for ListMarker<M> {
  type Selector = M::Selector;
  const MERGES: bool = true;
}

/// A set is taken whole or not at all.
impl<M: Marker> Marker for SetMarker<M> {
  type Selector = ();
  const MERGES: bool = true;
}

/// A selector is about the values. A key is always whole.
impl<K: Marker, V: Marker> Marker for MapMarker<K, V> {
  type Selector = V::Selector;
  const MERGES: bool = true;
}

impl<M: Marker> Marker for NullMarker<M> {
  type Selector = M::Selector;
  const NULLABLE: bool = true;
  const MERGES: bool = M::MERGES;
}

impl<F: Flavor, M: Wire<F>> Wire<F> for ListMarker<M> {
  const WIRE_TYPE: Option<F::WireType> = Some(F::LIST);
}

impl<F: Flavor, M: Wire<F>> Wire<F> for SetMarker<M> {
  const WIRE_TYPE: Option<F::WireType> = Some(F::LIST);
}

impl<F: Flavor, K: Wire<F>, V: Wire<F>> Wire<F> for MapMarker<K, V> {
  const WIRE_TYPE: Option<F::WireType> = Some(F::MAP);
}

impl<F: Flavor, M: Wire<F>> Wire<F> for NullMarker<M> {
  const WIRE_TYPE: Option<F::WireType> = M::WIRE_TYPE;
  const FIXED: Option<usize> = M::FIXED;
  const MIN_LEN: usize = M::MIN_LEN;
  const ZIGZAG: bool = M::ZIGZAG;
}

macro_rules! key_scalars {
  ($($schema:ty),*) => {$(
    impl<W> KeyMarker for ScalarMarker<$schema, W> {}
  )*};
}
key_scalars!(
  bool, char, u8, u16, u32, u64, u128, i8, i16, i32, i64, i128, [u8; 16], [u8; 32]
);
#[cfg(feature = "uuid_1")]
impl<W> KeyMarker for ScalarMarker<uuid_1::Uuid, W> {}
impl KeyMarker for StringMarker {}
impl KeyMarker for BytesMarker {}
impl<E> KeyMarker for EnumMarker<E> {}

/// The same schema type in another singular encoding (`wire = ...`).
///
/// A scalar's marker has an impl for each encoding `W` in its own set. [`NullMarker`] hands the
/// option inward, because it has one thing inside; a list or a set does not.
#[diagnostic::on_unimplemented(
  message = "`{Self}` does not support the wire encoding `{W}`",
  note = "`wire = fixed32` applies to 32-bit integers, `wire = fixed64` to 64-bit integers, `wire = fixed128` to 128-bit values, and `wire = varint` to varint-encoded scalars"
)]
pub trait WithWire<W>: Marker {
  /// The marker with the requested singular encoding.
  type Out: Marker<Selector = Self::Selector>;
}

/// The same schema type in another packed-container encoding (`packed = varint`).
///
/// [`NullMarker`], [`ListMarker`], and [`SetMarker`] hand the option inward.
#[diagnostic::on_unimplemented(
  message = "`{Self}` does not support the packed encoding `{W}`",
  note = "`packed = varint` applies to 16-, 32-, and 64-bit integers inside a packed list, set, or map"
)]
pub trait WithPacked<W>: Marker {
  /// The marker with the requested packed encoding.
  type Out: Marker<Selector = Self::Selector>;
}

/// Short form of `packed = ...` on a whole container field: a list, a set, or a nullable one.
///
/// A map has two packed elements (keys and values) and implements no `Repacked`: write
/// `map(key(packed = varint))` or `map(value(packed = varint))` instead.
#[diagnostic::on_unimplemented(
  message = "`{Self}` cannot be repacked as `{W}` at the field level",
  note = "`packed = varint` on a field applies to a list, a set, or a nullable list or set of 16-, 32-, or 64-bit integers; for a map, place `packed = varint` inside `key(..)` or `value(..)`"
)]
pub trait Repacked<W>: Marker {
  /// The container marker whose elements use `W`.
  type Out: Marker<Selector = Self::Selector>;
}

impl<M: WithWire<W>, W> WithWire<W> for NullMarker<M> {
  type Out = NullMarker<M::Out>;
}

impl<M: WithPacked<W>, W> WithPacked<W> for NullMarker<M> {
  type Out = NullMarker<M::Out>;
}

impl<M: WithPacked<W>, W> WithPacked<W> for ListMarker<M> {
  type Out = ListMarker<M::Out>;
}

impl<M: WithPacked<W>, W> WithPacked<W> for SetMarker<M> {
  type Out = SetMarker<M::Out>;
}

impl<M: WithPacked<W>, W> Repacked<W> for ListMarker<M> {
  type Out = ListMarker<M::Out>;
}

impl<M: WithPacked<W>, W> Repacked<W> for SetMarker<M> {
  type Out = SetMarker<M::Out>;
}

impl<M: Repacked<W>, W> Repacked<W> for NullMarker<M> {
  type Out = NullMarker<M::Out>;
}
