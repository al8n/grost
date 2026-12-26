//! Fixed-length arrays `[T; N]`.
//!
//! Without a label an array is a list of its elements, and is read under every allocator because
//! the array itself takes no heap memory. An input with more than `N` elements is refused with
//! [`DecodeErrorKind::CapacityExceeded`], and one with fewer than `N` elements with
//! [`DecodeErrorKind::LengthMismatch`].
//!
//! A fixed-length array cannot hold a half-filled value between streamed records, so it does not
//! implement [`Grow`](crate::codec::Grow). Use `Vec<T, A>` or `arrayvec::ArrayVec<T, N>` (behind
//! the `arrayvec_0_7` feature) where a list may arrive as a stream.

use crate::{
  codec::{Decode, Each, PartialDecode, Put},
  context::DecodeCx,
  error::{CompleteError, DecodeError, DecodeErrorKind, Edited},
  flavor::Flavor,
  limits::Budget,
  marker::{ListMarker, Wire},
  shape::{Complete, IntoOwnedList, IntoOwnedShape, Keep, OwnedShape, list::list},
};

list!([, const N: usize] [T; N]);

/// Maps each element of `array` through `f`, stopping at the first error.
fn map_array<T, U, const N: usize>(
  array: [T; N],
  mut f: impl FnMut(T) -> Result<U, CompleteError>,
) -> Result<[U; N], CompleteError> {
  let mut out: [Option<U>; N] = [const { None }; N];
  for (slot, item) in out.iter_mut().zip(array) {
    *slot = Some(f(item)?);
  }
  Ok(out.map(|slot| slot.expect("every slot of the array was filled")))
}

impl<T: OwnedShape, const N: usize> OwnedShape for [T; N] {
  type Partial = [T::Partial; N];
  type PartialValue = [T::Partial; N];
}

impl<T: Complete<A>, A, const N: usize> Complete<A> for [T; N] {
  fn into_partial(self, budget: &mut Budget<A>) -> Result<Self::Partial, CompleteError> {
    map_array(self, |item| item.into_partial(budget))
  }

  fn into_partial_value(
    self,
    budget: &mut Budget<A>,
  ) -> Result<Option<Self::PartialValue>, CompleteError> {
    map_array(self, |item| item.into_partial(budget)).map(Some)
  }

  fn complete(partial: Self::Partial, budget: &mut Budget<A>) -> Result<Self, CompleteError> {
    map_array(partial, |item| T::complete(item, budget))
  }

  fn complete_value(
    partial: Self::PartialValue,
    budget: &mut Budget<A>,
  ) -> Result<Self, CompleteError> {
    map_array(partial, |item| T::complete(item, budget))
  }
}

impl<S, R: Keep<S>, const N: usize> Keep<S> for [R; N] {
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    self.iter_mut().try_for_each(|item| item.keep(sel))
  }
}

/// Fills an array of `N` elements from a list sink.
struct ArraySink<T, const N: usize> {
  slots: [Option<T>; N],
  filled: usize,
}

impl<T, const N: usize> ArraySink<T, N> {
  const fn new() -> Self {
    Self {
      slots: [const { None }; N],
      filled: 0,
    }
  }

  fn finish(self, at: usize) -> Result<[T; N], DecodeError> {
    if self.filled != N {
      return Err(DecodeError::new(DecodeErrorKind::LengthMismatch, at));
    }
    Ok(
      self
        .slots
        .map(|slot| slot.expect("every slot of the array was filled")),
    )
  }
}

impl<T, const N: usize> Put<T> for &mut ArraySink<T, N> {
  #[inline]
  fn reserve<A>(&mut self, n: usize, at: usize, _: &mut Budget<A>) -> Result<(), DecodeError> {
    if n > N {
      return Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, at));
    }
    if n < N {
      return Err(DecodeError::new(DecodeErrorKind::LengthMismatch, at));
    }
    Ok(())
  }

  #[inline]
  fn room_for<A>(&mut self, _: &T, at: usize, _: &mut Budget<A>) -> Result<(), DecodeError> {
    if self.filled >= N {
      return Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, at));
    }
    Ok(())
  }

  #[inline]
  fn put(&mut self, item: T, at: usize) -> Result<(), DecodeError> {
    let Some(slot) = self.slots.get_mut(self.filled) else {
      return Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, at));
    };
    *slot = Some(item);
    self.filled += 1;
    Ok(())
  }
}

/// A sink that accepts only an empty list, for merging into an already full `[T; N]`.
struct EmptyOnly;

impl<T> Put<T> for EmptyOnly {
  #[inline]
  fn reserve<A>(&mut self, n: usize, at: usize, _: &mut Budget<A>) -> Result<(), DecodeError> {
    if n > 0 {
      return Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, at));
    }
    Ok(())
  }

  #[inline]
  fn room_for<A>(&mut self, _: &T, at: usize, _: &mut Budget<A>) -> Result<(), DecodeError> {
    Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, at))
  }

  #[inline]
  fn put(&mut self, _: T, at: usize) -> Result<(), DecodeError> {
    Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, at))
  }
}

impl<'de, F, M, T, A, const N: usize> Decode<'de, F, ListMarker<M>, A> for [T; N]
where
  F: Flavor,
  M: Wire<F>,
  T: Decode<'de, F, M, A>,
{
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError> {
    let at = F::offset(r);
    let mut sink = ArraySink::<T, N>::new();
    F::read_list::<M, _, _>(r, &mut Each::new(T::null, T::decode, &mut sink), cx)?;
    sink.finish(at)
  }

  fn merge(self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError> {
    F::read_list::<M, _, _>(r, &mut Each::new(T::null, T::decode, EmptyOnly), cx)?;
    Ok(self)
  }
}

impl<'de, F, M, T, A, const N: usize> PartialDecode<'de, F, ListMarker<M>, A> for [T; N]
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
    let at = F::offset(r);
    let mut sink = ArraySink::<T, N>::new();
    let one = |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>| T::partial_decode(r, sel, cx);
    F::read_list::<M, _, _>(r, &mut Each::new(T::null, one, &mut sink), cx)?;
    sink.finish(at)
  }

  fn partial_merge(
    self,
    r: &mut F::Reader<'de>,
    sel: &M::Selector,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError> {
    let one = |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>| T::partial_decode(r, sel, cx);
    F::read_list::<M, _, _>(r, &mut Each::new(T::null, one, EmptyOnly), cx)?;
    Ok(self)
  }
}

impl<F, T, L, A, const N: usize> IntoOwnedShape<F, [T; N], A> for L
where
  F: Flavor,
  L: IntoOwnedList<F, T, A>,
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F, A>) -> Result<[T; N], DecodeError> {
    let count = <L as IntoOwnedList<F, T, A>>::len(self);
    if count > N {
      return Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, 0));
    }
    if count < N {
      return Err(DecodeError::new(DecodeErrorKind::LengthMismatch, 0));
    }
    let mut sink = ArraySink::<T, N>::new();
    <L as IntoOwnedList<F, T, A>>::each_owned(self, cx, |item| (&mut sink).put(item, 0))?;
    sink.finish(0)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  use crate::{alloc::Allocator, shape::list::list_shape};

  list_shape!([, const N: usize, A: Allocator + Clone] [T; N], A, []);
}

#[cfg(test)]
mod tests {
  use crate::{
    codec::{Decode, Encode},
    context::{DecodeCx, SizeCx, WriteCx},
    error::DecodeErrorKind,
    groto::{Context, Groto, Out, Reader, encoding::Fixed32},
    marker::{BytesMarker, ListMarker, ScalarMarker},
  };

  #[test]
  fn core_only_array_round_trip_and_refusals() {
    let context = Context::default();
    let value = [1_u32, 2];
    let mut buf = [0_u8; 16];
    type M = ListMarker<ScalarMarker<u32, Fixed32>>;
    let mut sizes = SizeCx::new(&context);
    let len = <[u32; 2] as Encode<Groto, M>>::encoded_len(&value, &mut sizes);
    assert_eq!(len, 10);
    let mut wcx = WriteCx::after(sizes).unwrap();
    let mut out = Out::new(&mut buf[..len]);
    <[u32; 2] as Encode<Groto, M>>::encode(&value, &mut out, &mut wcx).unwrap();
    wcx.finish().unwrap();
    assert_eq!(&buf[..len], &[0x09, 0x02, 1, 0, 0, 0, 2, 0, 0, 0]);
    let back = <[u32; 2] as Decode<'_, Groto, M>>::decode(
      &mut Reader::new(&buf[..len]),
      &mut DecodeCx::new(&context),
    )
    .unwrap();
    assert_eq!(back, value);

    // Too many elements -> CapacityExceeded; too few -> LengthMismatch.
    let too_many = [0x0d, 0x03, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0];
    assert_eq!(
      <[u32; 2] as Decode<'_, Groto, M>>::decode(
        &mut Reader::new(&too_many),
        &mut DecodeCx::new(&context),
      )
      .map_err(|e| (e.kind(), e.offset())),
      Err((DecodeErrorKind::CapacityExceeded, 1))
    );
    let too_few = [0x05, 0x01, 1, 0, 0, 0];
    assert_eq!(
      <[u32; 2] as Decode<'_, Groto, M>>::decode(
        &mut Reader::new(&too_few),
        &mut DecodeCx::new(&context),
      )
      .map_err(|e| (e.kind(), e.offset())),
      Err((DecodeErrorKind::LengthMismatch, 1))
    );

    // BytesMarker core-only.
    let octets = [0x03, 0xde, 0xad, 0xbe];
    let back = <[u8; 3] as Decode<'_, Groto, BytesMarker>>::decode(
      &mut Reader::new(&octets),
      &mut DecodeCx::new(&context),
    )
    .unwrap();
    assert_eq!(back, [0xde, 0xad, 0xbe]);
    assert_eq!(
      <[u8; 2] as Decode<'_, Groto, BytesMarker>>::decode(
        &mut Reader::new(&octets),
        &mut DecodeCx::new(&context),
      )
      .map_err(|e| (e.kind(), e.offset())),
      Err((DecodeErrorKind::CapacityExceeded, 0))
    );
    assert_eq!(
      <[u8; 4] as Decode<'_, Groto, BytesMarker>>::decode(
        &mut Reader::new(&octets),
        &mut DecodeCx::new(&context),
      )
      .map_err(|e| (e.kind(), e.offset())),
      Err((DecodeErrorKind::LengthMismatch, 0))
    );
  }
}
