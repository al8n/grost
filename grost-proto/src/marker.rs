//! Markers: empty types that name the types of a schema.
//!
//! A codec is an impl for a Rust type *and* a marker. So one Rust type can have two encodings, as
//! `Vec<u8>` has one as a list of numbers and one as bytes, and an impl for one of them never
//! overlaps with one for the other.
//!
//! No value of a marker is ever needed.

use core::marker::PhantomData;

use crate::{
  codec::PartialEncode, context::DecodeCx, error::DecodeError, flavor::Flavor, selector::Selector,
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
}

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

  /// Reads one value.
  ///
  /// # Errors
  ///
  /// One for each rule of the encoding that the input breaks.
  fn decode_ref<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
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

/// A list whose elements are `M`.
pub struct ListMarker<M>(PhantomData<M>);

/// `M`, or null.
pub struct NullMarker<M>(PhantomData<M>);

impl<S, W> Sealed for ScalarMarker<S, W> {}
impl Sealed for StringMarker {}
impl Sealed for BytesMarker {}
impl<E> Sealed for EnumMarker<E> {}
impl<M> Sealed for ListMarker<M> {}
impl<M> Sealed for NullMarker<M> {}

impl<S, W> Marker for ScalarMarker<S, W> {
  type Selector = ();
}

impl Marker for StringMarker {
  type Selector = ();
}

impl Marker for BytesMarker {
  type Selector = ();
}

impl<E> Marker for EnumMarker<E> {
  type Selector = ();
}

impl<M: Marker> Marker for ListMarker<M> {
  type Selector = M::Selector;
}

impl<M: Marker> Marker for NullMarker<M> {
  type Selector = M::Selector;
  const NULLABLE: bool = true;
}

impl<F: Flavor, M: Wire<F>> Wire<F> for ListMarker<M> {
  const WIRE_TYPE: Option<F::WireType> = Some(F::LIST);
}

impl<F: Flavor, M: Wire<F>> Wire<F> for NullMarker<M> {
  const WIRE_TYPE: Option<F::WireType> = M::WIRE_TYPE;
  const FIXED: Option<usize> = M::FIXED;
  const MIN_LEN: usize = M::MIN_LEN;
  const ZIGZAG: bool = M::ZIGZAG;
}
