//! The codecs: how a value is written and read under a [marker](crate::marker).

use crate::{
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, EncodeError},
  flavor::Flavor,
  marker::Wire,
};

/// Writes a value as `M` under the flavor `F`.
///
/// The two passes have to agree: [`encode`](Self::encode) writes as many bytes as
/// [`encoded_len`](Self::encoded_len) said. A codec that does not is an
/// [`EncodeError::SizeMismatch`] in the container around it, and never more than an error.
pub trait Encode<F: Flavor, M: Wire<F>> {
  /// `false` only for `None` under [`NullMarker`](crate::marker::NullMarker). Whoever writes a value
  /// asks this first.
  #[inline]
  fn present(&self) -> bool {
    true
  }

  /// How many bytes the value takes, its own length included if it has one.
  fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize;

  /// Writes the value.
  ///
  /// # Errors
  ///
  /// Those of the writer.
  fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError>;
}

/// Writes what a selector wants of a value.
///
/// `sel` is not everything, for then the whole encoder is called. It can be nothing: then the value
/// is written, and nothing that stands inside it.
pub trait PartialEncode<F: Flavor, M: Wire<F>>: Encode<F, M> {
  /// How many bytes [`partial_encode`](Self::partial_encode) writes.
  fn partial_encoded_len(&self, sel: &M::Selector, cx: &mut SizeCx<'_, F>) -> usize;

  /// Writes what `sel` wants of the value.
  ///
  /// # Errors
  ///
  /// Those of the writer.
  fn partial_encode(
    &self,
    sel: &M::Selector,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError>;
}

/// Reads a value. One that borrows keeps what the input lends, and then `'de` outlives what is
/// borrowed.
///
/// After an error the reader means nothing any more.
#[diagnostic::on_unimplemented(
  message = "`{Self}` cannot be read as `{M}` under `{F}`",
  note = "a reference is read where the input can lend what it points to: `&str`, and `&[u8]` under the label `bytes`",
  note = "every other reference points to a value that no input holds, so a type with such a field is written and not read",
  note = "a `&'static str` in a type that has a lifetime is not read either: give the field that lifetime"
)]
pub trait Decode<'de, F: Flavor, M: Wire<F>>: Sized {
  /// What a null becomes: an element whose slot begins at `at`, or a field that did not come, of the
  /// message that begins there. `None` for every type that has no null.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](DecodeErrorKind::MemoryLimit) at `at`. A null in a `Box` takes memory, though it
  /// costs next to nothing in the input.
  #[inline]
  fn null(at: usize, cx: &mut DecodeCx<'_, F>) -> Result<Option<Self>, DecodeError> {
    let _ = (at, cx);
    Ok(None)
  }

  /// Reads one value.
  ///
  /// # Errors
  ///
  /// One for each rule of the encoding that the input breaks, at the item that breaks it, and one for
  /// each limit that it exceeds.
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError>;
}

/// Reads what a selector wants of a value.
///
/// After an error the reader means nothing any more.
pub trait PartialDecode<'de, F: Flavor, M: Wire<F>>: Sized {
  /// What a null becomes: an element whose slot begins at `at`, or a field that did not come, of the
  /// message that begins there. `None` for every type that has no null.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](DecodeErrorKind::MemoryLimit) at `at`. A null in a `Box` takes memory, though it
  /// costs next to nothing in the input.
  #[inline]
  fn null(at: usize, cx: &mut DecodeCx<'_, F>) -> Result<Option<Self>, DecodeError> {
    let _ = (at, cx);
    Ok(None)
  }

  /// Reads one value, and keeps what `sel` wants of it.
  ///
  /// # Errors
  ///
  /// As for [`Decode::decode`].
  fn partial_decode(
    r: &mut F::Reader<'de>,
    sel: &M::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError>;
}

/// How one element of a container is written: [whole](Whole), or [through a selector](Select).
pub trait ItemWriter<F: Flavor, M: Wire<F>, E: ?Sized> {
  /// Whether the element is there, and not a null.
  fn present(&self, item: &E) -> bool;

  /// How many bytes [`write`](Self::write) writes.
  fn len(&self, item: &E, cx: &mut SizeCx<'_, F>) -> usize;

  /// Writes the element, or the slot of a null.
  ///
  /// # Errors
  ///
  /// Those of the element's codec.
  fn write(
    &self,
    item: &E,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError>;
}

/// Writes each element whole.
#[derive(Debug, Clone, Copy)]
pub struct Whole;

/// Writes of each element what the selector wants.
#[derive(Debug, Clone, Copy)]
pub struct Select<'s, S>(pub &'s S);

impl<F: Flavor, M: Wire<F>, E: Encode<F, M> + ?Sized> ItemWriter<F, M, E> for Whole {
  #[inline]
  fn present(&self, item: &E) -> bool {
    item.present()
  }

  #[inline]
  fn len(&self, item: &E, cx: &mut SizeCx<'_, F>) -> usize {
    item.encoded_len(cx)
  }

  #[inline]
  fn write(
    &self,
    item: &E,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    item.encode(out, cx)
  }
}

impl<F: Flavor, M: Wire<F>, E: PartialEncode<F, M> + ?Sized> ItemWriter<F, M, E>
  for Select<'_, M::Selector>
{
  #[inline]
  fn present(&self, item: &E) -> bool {
    item.present()
  }

  #[inline]
  fn len(&self, item: &E, cx: &mut SizeCx<'_, F>) -> usize {
    item.partial_encoded_len(self.0, cx)
  }

  #[inline]
  fn write(
    &self,
    item: &E,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    item.partial_encode(self.0, out, cx)
  }
}

/// Who receives the elements of a container while it is read.
///
/// A sink is told where it stands, because an error names a place in the input, and a sink that gets
/// no reader cannot know one.
pub trait Elements<'de, F: Flavor> {
  /// Once, before element 0. `at` is where the count stands. `None`: this flavor does not know the
  /// count ahead.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](DecodeErrorKind::MemoryLimit) when the elements need more memory
  /// than is left.
  fn begin(
    &mut self,
    count: Option<usize>,
    at: usize,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError>;

  /// Reads one element that is there. Where [`begin`](Self::begin) was told no count, this charges it
  /// first.
  ///
  /// # Errors
  ///
  /// Those of the element's codec.
  fn value(&mut self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError>;

  /// A null. Its slot begins at `at`. Where [`begin`](Self::begin) was told no count, this charges
  /// the element, as [`value`](Self::value) does.
  ///
  /// # Errors
  ///
  /// [`UnexpectedNullElement`](DecodeErrorKind::UnexpectedNullElement) when the elements have no null,
  /// and [`MemoryLimit`](DecodeErrorKind::MemoryLimit) when the element needs more memory than is
  /// left.
  fn null(&mut self, at: usize, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError>;
}

/// How a borrowed list is read: `Vec<R>` collects, and a view of numbers keeps the bytes.
pub trait ReadList<'a, F: Flavor, M: Wire<F>, R>: Sized {
  /// The whole list, as one value. `one` reads an element, and `null` makes a null one.
  ///
  /// # Errors
  ///
  /// Those of [`Flavor::read_list`].
  fn read(
    r: &mut F::Reader<'a>,
    null: impl Fn(usize, &mut DecodeCx<'_, F>) -> Result<Option<R>, DecodeError>,
    one: impl FnMut(&mut F::Reader<'a>, &mut DecodeCx<'_, F>) -> Result<R, DecodeError>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError>;
}

/// The sink that makes elements: `null` and `one` say how, and `put` where they go.
pub(crate) struct Each<N, D, P> {
  null: N,
  one: D,
  put: P,
  counted: bool,
}

impl<N, D, P> Each<N, D, P> {
  #[inline]
  pub(crate) const fn new(null: N, one: D, put: P) -> Self {
    Self {
      null,
      one,
      put,
      counted: false,
    }
  }
}

/// Where an [`Each`] puts its elements.
pub(crate) trait Put<R> {
  /// The memory that one element takes there.
  const SIZE: usize;

  /// Makes room for exactly `n` elements.
  fn reserve(&mut self, n: usize);

  fn put(&mut self, item: R);
}

impl<'de, F, R, N, D, P> Elements<'de, F> for Each<N, D, P>
where
  F: Flavor,
  N: Fn(usize, &mut DecodeCx<'_, F>) -> Result<Option<R>, DecodeError>,
  D: FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F>) -> Result<R, DecodeError>,
  P: Put<R>,
{
  #[inline]
  fn begin(
    &mut self,
    count: Option<usize>,
    at: usize,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError> {
    self.counted = count.is_some();
    if let Some(count) = count {
      cx.budget().charge_elements(count, P::SIZE, at)?;
      self.put.reserve(count);
    }
    Ok(())
  }

  #[inline]
  fn value(&mut self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    if !self.counted {
      cx.budget().charge_elements(1, P::SIZE, F::offset(r))?;
    }
    let item = (self.one)(r, cx)?;
    self.put.put(item);
    Ok(())
  }

  #[inline]
  fn null(&mut self, at: usize, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    let item =
      (self.null)(at, cx)?.ok_or(DecodeError::new(DecodeErrorKind::UnexpectedNullElement, at))?;
    if !self.counted {
      cx.budget().charge_elements(1, P::SIZE, at)?;
    }
    self.put.put(item);
    Ok(())
  }
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
