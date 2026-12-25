//! Fixed-capacity inline vectors (`arrayvec::ArrayVec<T, CAP>`), behind feature `arrayvec_0_7`.
//!
//! `ArrayVec` takes no heap memory and is read under every allocator. An input whose length
//! exceeds `CAP` (including across records under `ProtobufMerge` or streaming) is refused with
//! [`DecodeErrorKind::CapacityExceeded`].

use arrayvec_0_7::ArrayVec;

use crate::{
  codec::{Decode, Each, Encode, Grow, PartialDecode, PartialEncode, Put},
  context::{DecodeCx, SizeCx, WriteCx},
  error::{CompleteError, DecodeError, DecodeErrorKind, Edited, EncodeError},
  flavor::Flavor,
  groto::{Groto, Out, Reader},
  limits::Budget,
  marker::{BytesMarker, ListMarker, Wire},
  shape::{Complete, IntoOwnedList, IntoOwnedShape, Keep, OwnedShape, list::list},
};

list!([, const CAP: usize] ArrayVec<T, CAP>);

fn map_arrayvec<T, U, const CAP: usize>(
  list: ArrayVec<T, CAP>,
  mut f: impl FnMut(T) -> Result<U, CompleteError>,
) -> Result<ArrayVec<U, CAP>, CompleteError> {
  let mut mapped = ArrayVec::new();
  for item in list {
    let _ = mapped.try_push(f(item)?);
  }
  Ok(mapped)
}

impl<T: OwnedShape, const CAP: usize> OwnedShape for ArrayVec<T, CAP> {
  type Partial = ArrayVec<T::Partial, CAP>;
  type PartialValue = ArrayVec<T::Partial, CAP>;
}

impl<T: Complete<A>, A, const CAP: usize> Complete<A> for ArrayVec<T, CAP> {
  fn into_partial(self, budget: &mut Budget<A>) -> Result<Self::Partial, CompleteError> {
    map_arrayvec(self, |item| item.into_partial(budget))
  }

  fn into_partial_value(
    self,
    budget: &mut Budget<A>,
  ) -> Result<Option<Self::PartialValue>, CompleteError> {
    map_arrayvec(self, |item| item.into_partial(budget)).map(Some)
  }

  fn complete(partial: Self::Partial, budget: &mut Budget<A>) -> Result<Self, CompleteError> {
    map_arrayvec(partial, |item| T::complete(item, budget))
  }

  fn complete_value(
    partial: Self::PartialValue,
    budget: &mut Budget<A>,
  ) -> Result<Self, CompleteError> {
    map_arrayvec(partial, |item| T::complete(item, budget))
  }
}

impl<S, R: Keep<S>, const CAP: usize> Keep<S> for ArrayVec<R, CAP> {
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    self.iter_mut().try_for_each(|item| item.keep(sel))
  }
}

impl<T, const CAP: usize> Put<T> for &mut ArrayVec<T, CAP> {
  #[inline]
  fn reserve<A>(&mut self, n: usize, at: usize, _: &mut Budget<A>) -> Result<(), DecodeError> {
    if n > CAP - self.len() {
      return Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, at));
    }
    Ok(())
  }

  #[inline]
  fn room_for<A>(&mut self, _: &T, at: usize, _: &mut Budget<A>) -> Result<(), DecodeError> {
    if self.is_full() {
      return Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, at));
    }
    Ok(())
  }

  #[inline]
  fn put(&mut self, item: T, at: usize) -> Result<(), DecodeError> {
    self
      .try_push(item)
      .map_err(|_| DecodeError::new(DecodeErrorKind::CapacityExceeded, at))
  }
}

impl<'de, F, M, T, A, const CAP: usize> Decode<'de, F, ListMarker<M>, A> for ArrayVec<T, CAP>
where
  F: Flavor,
  M: Wire<F>,
  T: Decode<'de, F, M, A>,
{
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError> {
    let mut items = Self::new();
    F::read_list::<M, _, _>(r, &mut Each::new(T::null, T::decode, &mut items), cx)?;
    Ok(items)
  }

  fn merge(
    mut self,
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError> {
    F::read_list::<M, _, _>(r, &mut Each::new(T::null, T::decode, &mut self), cx)?;
    Ok(self)
  }
}

impl<'de, F, M, T, A, const CAP: usize> PartialDecode<'de, F, ListMarker<M>, A> for ArrayVec<T, CAP>
where
  F: Flavor,
  M: Wire<F>,
  T: PartialDecode<'de, F, M, A>,
{
  fn partial_decode(
    r: &mut F::Reader<'de>,
    sel: &M::Selector,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError> {
    let mut items = Self::new();
    let one = |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>| T::partial_decode(r, sel, cx);
    F::read_list::<M, _, _>(r, &mut Each::new(T::null, one, &mut items), cx)?;
    Ok(items)
  }

  fn partial_merge(
    mut self,
    r: &mut F::Reader<'de>,
    sel: &M::Selector,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError> {
    let one = |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>| T::partial_decode(r, sel, cx);
    F::read_list::<M, _, _>(r, &mut Each::new(T::null, one, &mut self), cx)?;
    Ok(self)
  }
}

impl<'a, F: Flavor, T, A, const CAP: usize> Grow<'a, F, T, A> for ArrayVec<T, CAP> {
  fn grow(
    container: &mut Option<Self>,
    item: T,
    at: usize,
    _: F::Record<'a>,
    _: &mut DecodeCx<'_, F, A>,
  ) -> Result<(), DecodeError> {
    let list = container.get_or_insert_with(Self::new);
    list
      .try_push(item)
      .map_err(|_| DecodeError::new(DecodeErrorKind::CapacityExceeded, at))
  }

  fn join(
    mut self,
    more: Self,
    at: usize,
    _: F::Record<'a>,
    _: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError> {
    if more.len() > CAP - self.len() {
      return Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, at));
    }
    for item in more {
      self
        .try_push(item)
        .map_err(|_| DecodeError::new(DecodeErrorKind::CapacityExceeded, at))?;
    }
    Ok(self)
  }
}

impl<F, T, L, A, const CAP: usize> IntoOwnedShape<F, ArrayVec<T, CAP>, A> for L
where
  F: Flavor,
  L: IntoOwnedList<F, T, A>,
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F, A>) -> Result<ArrayVec<T, CAP>, DecodeError> {
    let count = <L as IntoOwnedList<F, T, A>>::len(self);
    if count > CAP {
      return Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, 0));
    }
    let mut items = ArrayVec::new();
    <L as IntoOwnedList<F, T, A>>::each_owned(self, cx, |item| {
      items
        .try_push(item)
        .map_err(|_| DecodeError::new(DecodeErrorKind::CapacityExceeded, 0))
    })?;
    Ok(items)
  }
}

impl<const CAP: usize> Encode<Groto, BytesMarker> for ArrayVec<u8, CAP> {
  #[inline]
  fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    <[u8] as Encode<Groto, BytesMarker>>::encoded_len(self, cx)
  }

  #[inline]
  fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    <[u8] as Encode<Groto, BytesMarker>>::encode(self, out, cx)
  }
}

impl<const CAP: usize> PartialEncode<Groto, BytesMarker> for ArrayVec<u8, CAP> {
  #[inline]
  fn partial_encoded_len(&self, _: &(), cx: &mut SizeCx<'_, Groto>) -> usize {
    <[u8] as Encode<Groto, BytesMarker>>::encoded_len(self, cx)
  }

  #[inline]
  fn partial_encode(
    &self,
    _: &(),
    out: &mut Out<'_>,
    cx: &mut WriteCx<'_, Groto>,
  ) -> Result<(), EncodeError> {
    <[u8] as Encode<Groto, BytesMarker>>::encode(self, out, cx)
  }
}

impl<'de, const CAP: usize, A> Decode<'de, Groto, BytesMarker, A> for ArrayVec<u8, CAP> {
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let bytes = <&'de [u8] as Decode<'de, Groto, BytesMarker, A>>::decode(r, cx)?;
    let mut out = Self::new();
    out
      .try_extend_from_slice(bytes)
      .map_err(|_| DecodeError::new(DecodeErrorKind::CapacityExceeded, at))?;
    Ok(out)
  }
}

impl<'de, const CAP: usize, A> PartialDecode<'de, Groto, BytesMarker, A> for ArrayVec<u8, CAP> {
  #[inline]
  fn partial_decode(
    r: &mut Reader<'de>,
    _: &(),
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    <Self as Decode<'de, Groto, BytesMarker, A>>::decode(r, cx)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  use arrayvec_0_7::ArrayVec;

  use crate::{alloc::Allocator, shape::list::list_shape};

  list_shape!([, const CAP: usize, A: Allocator + Clone] ArrayVec<T, CAP>, A, []);
}

#[cfg(test)]
mod tests {
  use arrayvec_0_7::ArrayVec;

  use crate::{
    codec::{Decode, Encode},
    context::{DecodeCx, SizeCx, WriteCx},
    error::DecodeErrorKind,
    groto::{Context, Groto, Out, Reader, encoding::Fixed32},
    marker::{BytesMarker, ListMarker, ScalarMarker},
  };

  #[test]
  fn core_only_arrayvec_round_trip_and_overflow() {
    let context = Context::default();
    let mut value = ArrayVec::<u32, 3>::new();
    value.push(1);
    value.push(2);
    type M = ListMarker<ScalarMarker<u32, Fixed32>>;
    let mut buf = [0_u8; 16];
    let mut sizes = SizeCx::new(&context);
    let len = <ArrayVec<u32, 3> as Encode<Groto, M>>::encoded_len(&value, &mut sizes);
    assert_eq!(len, 10);
    let mut wcx = WriteCx::after(sizes).unwrap();
    let mut out = Out::new(&mut buf[..len]);
    <ArrayVec<u32, 3> as Encode<Groto, M>>::encode(&value, &mut out, &mut wcx).unwrap();
    wcx.finish().unwrap();
    assert_eq!(&buf[..len], &[0x09, 0x02, 1, 0, 0, 0, 2, 0, 0, 0]);
    let back = <ArrayVec<u32, 3> as Decode<'_, Groto, M>>::decode(
      &mut Reader::new(&buf[..len]),
      &mut DecodeCx::new(&context),
    )
    .unwrap();
    assert_eq!(back, value);

    let too_many = [0x11, 0x04, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0];
    assert_eq!(
      <ArrayVec<u32, 3> as Decode<'_, Groto, M>>::decode(
        &mut Reader::new(&too_many),
        &mut DecodeCx::new(&context),
      )
      .map_err(|e| (e.kind(), e.offset())),
      Err((DecodeErrorKind::CapacityExceeded, 1))
    );

    let octets = [0x04, 1, 2, 3, 4];
    assert_eq!(
      <ArrayVec<u8, 3> as Decode<'_, Groto, BytesMarker>>::decode(
        &mut Reader::new(&octets),
        &mut DecodeCx::new(&context),
      )
      .map_err(|e| (e.kind(), e.offset())),
      Err((DecodeErrorKind::CapacityExceeded, 0))
    );
  }
}
