use std::vec::Vec;

use crate::{
  codec::{Decode, Encode, PartialDecode, PartialEncode, ReadList, Whole},
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, EncodeError},
  flavor::Flavor,
  marker::{SetMarker, Wire},
};

/// What is written as a set: as a list, but whole or not at all. The type needs `iter`.
macro_rules! written_set {
  ($($ty:ty),*) => {$(
    impl<F: Flavor, M: Wire<F>, T: Encode<F, M>> Encode<F, SetMarker<M>> for $ty {
      fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
        F::list_len::<M, T, _, _>(self.iter(), &Whole, cx)
      }

      fn encode(
        &self,
        out: &mut F::Writer<'_>,
        cx: &mut WriteCx<'_, F>,
      ) -> Result<(), EncodeError> {
        F::write_list::<M, T, _, _>(self.iter(), &Whole, out, cx)
      }
    }

    impl<F: Flavor, M: Wire<F>, T: Encode<F, M>> PartialEncode<F, SetMarker<M>> for $ty {
      fn partial_encoded_len(&self, _: &(), cx: &mut SizeCx<'_, F>) -> usize {
        <Self as Encode<F, SetMarker<M>>>::encoded_len(self, cx)
      }

      fn partial_encode(
        &self,
        _: &(),
        out: &mut F::Writer<'_>,
        cx: &mut WriteCx<'_, F>,
      ) -> Result<(), EncodeError> {
        <Self as Encode<F, SetMarker<M>>>::encode(self, out, cx)
      }
    }
  )*};
}
written_set!(Vec<T>);

/// A borrowed set. It keeps what comes twice, because to look for it would need memory.
impl<'de, F: Flavor, M: Wire<F>, T: Decode<'de, F, M>> Decode<'de, F, SetMarker<M>> for Vec<T> {
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    <Self as ReadList<'de, F, M, T>>::read(r, T::null, T::decode, cx)
  }
}

impl<'de, F: Flavor, M: Wire<F>, T: Decode<'de, F, M>> PartialDecode<'de, F, SetMarker<M>>
  for Vec<T>
{
  fn partial_decode(
    r: &mut F::Reader<'de>,
    _: &(),
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    <Self as Decode<'de, F, SetMarker<M>>>::decode(r, cx)
  }
}
