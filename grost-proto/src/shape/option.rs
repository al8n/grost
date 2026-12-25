use crate::{
  codec::{Decode, Encode, PartialDecode, PartialEncode},
  context::{DecodeCx, SizeCx, WriteCx},
  error::{CompleteError, DecodeError, Edited, EncodeError},
  flavor::Flavor,
  limits::Budget,
  marker::{NullMarker, Wire},
  shape::{Complete, Encodable, IntoOwnedShape, Keep, Maybe, Never, OwnedShape, Selectable},
};

/// Only where `T` has no null: the format has one, so `Some(None)` would come back as `None`.
impl<T: Selectable<Null = Never>> Selectable for Option<T> {
  type Selector = T::Selector;
  type Null = Maybe;
}

impl<T: OwnedShape + Selectable<Null = Never>> OwnedShape for Option<T> {
  type Partial = Option<T::Partial>;
  type PartialValue = T::PartialValue;
}

impl<T: Complete + Selectable<Null = Never>> Complete for Option<T> {
  fn absent(_: &mut Budget) -> Result<Option<Self>, CompleteError> {
    Ok(Some(None))
  }

  fn into_partial(self, budget: &mut Budget) -> Result<Self::Partial, CompleteError> {
    self.map(|value| value.into_partial(budget)).transpose()
  }

  fn into_partial_value(
    self,
    budget: &mut Budget,
  ) -> Result<Option<Self::PartialValue>, CompleteError> {
    match self {
      Some(value) => value.into_partial_value(budget),
      None => Ok(None),
    }
  }

  fn complete(partial: Self::Partial, budget: &mut Budget) -> Result<Self, CompleteError> {
    partial.map(|value| T::complete(value, budget)).transpose()
  }

  fn complete_value(
    partial: Self::PartialValue,
    budget: &mut Budget,
  ) -> Result<Self, CompleteError> {
    T::complete_value(partial, budget).map(Some)
  }
}

impl<S, R: Keep<S>> Keep<S> for Option<R> {
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    match self {
      Some(r) => r.keep(sel),
      None => Ok(()),
    }
  }
}

impl<F: Flavor, T: Encodable<F> + Selectable<Null = Never>> Encodable<F> for Option<T> {
  type Value = <T as Encodable<F>>::Value;
  type Single = NullMarker<<T as Encodable<F>>::Single>;
  type Element = NullMarker<<T as Encodable<F>>::Element>;
  const STREAM_ELEMENT: Option<F::WireType> = <T as Encodable<F>>::STREAM_ELEMENT;
}

impl<F: Flavor, M: Wire<F>, T: Encode<F, M>> Encode<F, NullMarker<M>> for Option<T> {
  #[inline]
  fn present(&self) -> bool {
    self.is_some()
  }

  #[inline]
  fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    match self {
      Some(value) => value.encoded_len(cx),
      None => F::null_len::<M>(),
    }
  }

  #[inline]
  fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    match self {
      Some(value) => value.encode(out, cx),
      None => F::write_null::<M>(out),
    }
  }
}

impl<F: Flavor, M: Wire<F>, T: PartialEncode<F, M>> PartialEncode<F, NullMarker<M>> for Option<T> {
  #[inline]
  fn partial_encoded_len(&self, sel: &M::Selector, cx: &mut SizeCx<'_, F>) -> usize {
    match self {
      Some(value) => value.partial_encoded_len(sel, cx),
      None => F::null_len::<M>(),
    }
  }

  #[inline]
  fn partial_encode(
    &self,
    sel: &M::Selector,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    match self {
      Some(value) => value.partial_encode(sel, out, cx),
      None => F::write_null::<M>(out),
    }
  }
}

impl<'de, F: Flavor, M: Wire<F>, T: Decode<'de, F, M>> Decode<'de, F, NullMarker<M>> for Option<T> {
  #[inline]
  fn null(_: usize, _: &mut DecodeCx<'_, F>) -> Result<Option<Self>, DecodeError> {
    Ok(Some(None))
  }

  #[inline]
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    T::decode(r, cx).map(Some)
  }

  #[inline]
  fn merge(self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    match self {
      Some(value) => T::merge(value, r, cx).map(Some),
      None => T::decode(r, cx).map(Some),
    }
  }
}

impl<'de, F: Flavor, M: Wire<F>, T: PartialDecode<'de, F, M>> PartialDecode<'de, F, NullMarker<M>>
  for Option<T>
{
  #[inline]
  fn null(_: usize, _: &mut DecodeCx<'_, F>) -> Result<Option<Self>, DecodeError> {
    Ok(Some(None))
  }

  #[inline]
  fn partial_decode(
    r: &mut F::Reader<'de>,
    sel: &M::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    T::partial_decode(r, sel, cx).map(Some)
  }

  #[inline]
  fn partial_merge(
    self,
    r: &mut F::Reader<'de>,
    sel: &M::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    match self {
      Some(value) => T::partial_merge(value, r, sel, cx).map(Some),
      None => T::partial_decode(r, sel, cx).map(Some),
    }
  }
}

impl<F: Flavor, T, R: IntoOwnedShape<F, T>> IntoOwnedShape<F, Option<T>> for Option<R> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<Option<T>, DecodeError> {
    match self {
      Some(r) => r.to_owned_shape(cx).map(Some),
      None => Ok(None),
    }
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod shapes {
  use std::vec::Vec;

  use super::*;
  use crate::shape::Shape;

  impl<F: Flavor, T: Shape<F> + Selectable<Null = Never>> Shape<F> for Option<T> {
    type Ref<'a>
      = Option<T::Ref<'a>>
    where
      Self: 'a;
    type PartialRef<'a>
      = Option<T::PartialRef<'a>>
    where
      Self: 'a;
    type PartialRefValue<'a>
      = T::PartialRefValue<'a>
    where
      Self: 'a;
    type ListRef<'a>
      = T::NullListRef<'a>
    where
      Self: 'a;
    // No field reaches this one, and the last of the four: `Option<Option<T>>` is not `Selectable`.
    type NullListRef<'a>
      = Vec<Option<Option<T::Ref<'a>>>>
    where
      Self: 'a;
    type PartialListRef<'a>
      = T::NullPartialListRef<'a>
    where
      Self: 'a;
    type NullPartialListRef<'a>
      = Vec<Option<Option<T::PartialRef<'a>>>>
    where
      Self: 'a;

    fn null_ref<'a>(_: usize, _: &mut DecodeCx<'_, F>) -> Result<Option<Self::Ref<'a>>, DecodeError>
    where
      Self: 'a,
    {
      Ok(Some(None))
    }

    fn null_partial_ref<'a>(
      _: usize,
      _: &mut DecodeCx<'_, F>,
    ) -> Result<Option<Self::PartialRef<'a>>, DecodeError>
    where
      Self: 'a,
    {
      Ok(Some(None))
    }

    fn decode_ref<'a>(
      r: &mut F::Reader<'a>,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self::Ref<'a>, DecodeError>
    where
      Self: 'a,
    {
      T::decode_ref(r, cx).map(Some)
    }

    fn decode_ref_element<'a>(
      r: &mut F::Reader<'a>,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self::Ref<'a>, DecodeError>
    where
      Self: 'a,
    {
      T::decode_ref_element(r, cx).map(Some)
    }

    fn decode_partial_ref<'a>(
      r: &mut F::Reader<'a>,
      sel: &T::Selector,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self::PartialRefValue<'a>, DecodeError>
    where
      Self: 'a,
    {
      T::decode_partial_ref(r, sel, cx)
    }

    fn decode_partial_ref_single<'a>(
      r: &mut F::Reader<'a>,
      sel: &T::Selector,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self::PartialRef<'a>, DecodeError>
    where
      Self: 'a,
    {
      T::decode_partial_ref_single(r, sel, cx).map(Some)
    }

    fn decode_partial_ref_element<'a>(
      r: &mut F::Reader<'a>,
      sel: &T::Selector,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self::PartialRef<'a>, DecodeError>
    where
      Self: 'a,
    {
      T::decode_partial_ref_element(r, sel, cx).map(Some)
    }
  }
}
