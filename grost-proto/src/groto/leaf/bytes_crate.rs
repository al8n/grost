//! `bytes::Bytes`, behind feature `bytes_1`.
//!
//! Without a label it is bytes; under `list(..)` it is a list of `u8`. `bytes::Bytes` always takes
//! its memory from `Global`, so it is read under `Global` alone.

use bytes_1::Bytes;

use crate::{
  codec::{EachRef, Encode, PartialEncode, Select, Whole},
  context::{SizeCx, WriteCx},
  error::EncodeError,
  flavor::Flavor,
  groto::{Groto, Out, WireType},
  marker::{BytesMarker, ListMarker, Wire},
  shape::{Encodable, leaf::leaf_partial_encode},
};

crate::__whole_leaf!(Bytes);

impl Encode<Groto, BytesMarker> for Bytes {
  #[inline]
  fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    <[u8] as Encode<Groto, BytesMarker>>::encoded_len(self, cx)
  }

  #[inline]
  fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    <[u8] as Encode<Groto, BytesMarker>>::encode(self, out, cx)
  }
}

leaf_partial_encode!(Groto, BytesMarker, Bytes);

impl Encodable<Groto> for Bytes {
  type Value = BytesMarker;
  type Single = BytesMarker;
  type Element = BytesMarker;
  const STREAM_ELEMENT: Option<WireType> = None;
}

impl<F: Flavor, M: Wire<F>> Encode<F, ListMarker<M>> for Bytes
where
  u8: Encode<F, M>,
{
  fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    F::list_len::<M, u8, _, _>(self.iter(), &Whole, cx)
  }

  fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    F::write_list::<M, u8, _, _>(self.iter(), &Whole, out, cx)
  }
}

impl<F: Flavor, M: Wire<F>> PartialEncode<F, ListMarker<M>> for Bytes
where
  u8: PartialEncode<F, M>,
{
  fn partial_encoded_len(&self, sel: &M::Selector, cx: &mut SizeCx<'_, F>) -> usize {
    F::list_len::<M, u8, _, _>(self.iter(), &Select(sel), cx)
  }

  fn partial_encode(
    &self,
    sel: &M::Selector,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    F::write_list::<M, u8, _, _>(self.iter(), &Select(sel), out, cx)
  }
}

impl EachRef<u8> for Bytes {
  #[inline]
  fn each<X>(&self, f: impl FnMut(&u8) -> Result<(), X>) -> Result<(), X> {
    self.iter().try_for_each(f)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  use std::vec::Vec;

  use super::*;
  use crate::{
    alloc::Global,
    codec::{Decode, Grow, PartialDecode},
    context::DecodeCx,
    error::{DecodeError, DecodeErrorKind},
    groto::Reader,
    limits::Budget,
    shape::{
      IntoOwnedList, IntoOwnedShape, Shape,
      leaf::leaf_partial_decode,
      list::{one_form, push, vec_lists},
    },
  };

  /// Turns `bytes` into a `Bytes` without extra allocation: `From<Vec<u8>>` keeps the buffer
  /// directly only when `len == capacity`, and otherwise calls infallible `Box::new`.
  fn into_bytes(bytes: Vec<u8>, at: usize) -> Result<Bytes, DecodeError> {
    if bytes.is_empty() {
      return Ok(Bytes::new());
    }
    if bytes.len() == bytes.capacity() {
      return Ok(Bytes::from(bytes));
    }
    let mut exact = Vec::new();
    exact
      .try_reserve_exact(bytes.len())
      .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))?;
    exact.extend_from_slice(&bytes);
    Ok(Bytes::from(exact))
  }

  /// Copies `first` followed by `second` into one exact-capacity buffer so wrapping in `Bytes`
  /// makes no further allocation. `paid` bytes were charged already.
  fn concat(
    first: &[u8],
    second: &[u8],
    paid: usize,
    at: usize,
    budget: &mut Budget<Global>,
  ) -> Result<Bytes, DecodeError> {
    let total = first
      .len()
      .checked_add(second.len())
      .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
    budget.charge_elements(total.saturating_sub(paid), 1, at)?;
    let mut joined = Vec::new();
    joined
      .try_reserve_exact(total)
      .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))?;
    joined.extend_from_slice(first);
    joined.extend_from_slice(second);
    Ok(Bytes::from(joined))
  }

  impl<'de> Decode<'de, Groto, BytesMarker> for Bytes {
    fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
      let at = r.offset();
      let bytes = <&'de [u8] as Decode<'de, Groto, BytesMarker>>::decode(r, cx)?;
      if bytes.is_empty() {
        return Ok(Self::new());
      }
      let mut copy = Vec::new();
      cx.budget().make_exact_room(&mut copy, bytes.len(), at)?;
      copy.extend_from_slice(bytes);
      into_bytes(copy, at)
    }
  }

  leaf_partial_decode!([] Groto, BytesMarker, Bytes, Global);

  impl IntoOwnedShape<Groto, Bytes> for &[u8] {
    fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Bytes, DecodeError> {
      if self.is_empty() {
        return Ok(Bytes::new());
      }
      let mut copy = Vec::new();
      cx.budget().make_exact_room(&mut copy, self.len(), 0)?;
      copy.extend_from_slice(self);
      into_bytes(copy, 0)
    }
  }

  impl Shape<Groto> for Bytes {
    type Ref<'a>
      = &'a [u8]
    where
      Self: 'a;
    type PartialRef<'a>
      = &'a [u8]
    where
      Self: 'a;
    type PartialRefValue<'a>
      = &'a [u8]
    where
      Self: 'a;
    vec_lists!(Global);
    one_form!(Groto, Global);

    #[inline]
    fn decode_ref<'a>(
      r: &mut Reader<'a>,
      cx: &mut DecodeCx<'_, Groto>,
    ) -> Result<&'a [u8], DecodeError>
    where
      Self: 'a,
    {
      <&'a [u8] as Decode<'a, Groto, BytesMarker>>::decode(r, cx)
    }

    #[inline]
    fn decode_partial_ref<'a>(
      r: &mut Reader<'a>,
      _: &(),
      cx: &mut DecodeCx<'_, Groto>,
    ) -> Result<&'a [u8], DecodeError>
    where
      Self: 'a,
    {
      <&'a [u8] as Decode<'a, Groto, BytesMarker>>::decode(r, cx)
    }
  }

  impl<'de, F, M> Decode<'de, F, ListMarker<M>> for Bytes
  where
    F: Flavor,
    M: Wire<F>,
    u8: Decode<'de, F, M>,
  {
    fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let items = <Vec<u8> as Decode<'de, F, ListMarker<M>>>::decode(r, cx)?;
      into_bytes(items, at)
    }

    fn merge(self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let more = <Vec<u8> as Decode<'de, F, ListMarker<M>>>::decode(r, cx)?;
      if more.is_empty() {
        return Ok(self);
      }
      if self.is_empty() {
        return into_bytes(more, at);
      }
      let paid = self.len().saturating_add(more.capacity());
      concat(&self, &more, paid, at, cx.budget())
    }
  }

  impl<'de, F, M> PartialDecode<'de, F, ListMarker<M>> for Bytes
  where
    F: Flavor,
    M: Wire<F>,
    u8: PartialDecode<'de, F, M>,
  {
    fn partial_decode(
      r: &mut F::Reader<'de>,
      sel: &M::Selector,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let items = <Vec<u8> as PartialDecode<'de, F, ListMarker<M>>>::partial_decode(r, sel, cx)?;
      into_bytes(items, at)
    }

    fn partial_merge(
      self,
      r: &mut F::Reader<'de>,
      sel: &M::Selector,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let more = <Vec<u8> as PartialDecode<'de, F, ListMarker<M>>>::partial_decode(r, sel, cx)?;
      if more.is_empty() {
        return Ok(self);
      }
      if self.is_empty() {
        return into_bytes(more, at);
      }
      let paid = self.len().saturating_add(more.capacity());
      concat(&self, &more, paid, at, cx.budget())
    }
  }

  impl<'a, F: Flavor> Grow<'a, F, u8> for Bytes {
    fn grow(
      container: &mut Option<Self>,
      item: u8,
      at: usize,
      _: F::Record<'a>,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<(), DecodeError> {
      let grown = match container {
        Some(existing) if !existing.is_empty() => {
          concat(existing, &[item], existing.len(), at, cx.budget())?
        }
        _ => concat(&[], &[item], 0, at, cx.budget())?,
      };
      *container = Some(grown);
      Ok(())
    }

    fn join(
      self,
      more: Self,
      at: usize,
      _: F::Record<'a>,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self, DecodeError> {
      if more.is_empty() {
        return Ok(self);
      }
      if self.is_empty() {
        return Ok(more);
      }
      let paid = self.len().saturating_add(more.len());
      concat(&self, &more, paid, at, cx.budget())
    }
  }

  impl<F: Flavor, L: IntoOwnedList<F, u8>> IntoOwnedShape<F, Bytes> for L {
    fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<Bytes, DecodeError> {
      let count = self.len();
      if count == 0 {
        return Ok(Bytes::new());
      }
      let mut items = Vec::new();
      cx.budget().make_exact_room(&mut items, count, 0)?;
      self.each_owned(cx, |item| push(&mut items, item, 0))?;
      into_bytes(items, 0)
    }
  }
}
