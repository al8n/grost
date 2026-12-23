//! A field whose label decides: `#[grost(tag = 1, bytes)] data: Vec<u8>`. The same Rust type
//! is a list of numbers without the label. The marker names what borrows, so no `Shape` is asked.
use crate::{grost::*, groto::*, leaf_partial_encode};

/// A leaf marker in one flavor: what a borrowed shape holds for it, whatever owned type the field
/// has.
pub trait Leaf<F: Flavor>: Wire<F> + Sized {
  type Ref<'a>: PartialEncode<F, Self> + Forward<F, Self>
  where
    Self: 'a;
  fn decode_ref<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a;
}
pub struct BytesMarker;
impl sealed::Sealed for BytesMarker {}
impl Marker for BytesMarker {
  type Selector = bool;
}
impl Wire<Groto> for BytesMarker {
  const WIRE_TYPE: Option<WireType> = Some(WireType::Len);
}
impl Leaf<Groto> for BytesMarker {
  type Ref<'a>
    = &'a [u8]
  where
    Self: 'a;
  fn decode_ref<'a>(
    r: &mut Reader<'a>,
    _: &mut DecodeCx<'_, Groto>,
  ) -> Result<&'a [u8], DecodeError>
  where
    Self: 'a,
  {
    r.sub().map(|mut s| s.rest())
  }
}
impl Encode<Groto, BytesMarker> for [u8] {
  fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
    varint_len(self.len() as u64) + self.len()
  }
  fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    put_varint(out.buf, self.len() as u64);
    out.buf.extend_from_slice(self);
    Ok(())
  }
}
leaf_partial_encode!(Groto, BytesMarker, [u8]);
impl Forward<Groto, BytesMarker> for &[u8] {}
impl<'de: 'a, 'a> Decode<'de, Groto, BytesMarker> for &'a [u8] {
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    <BytesMarker as Leaf<Groto>>::decode_ref(r, cx)
  }
}
// beside `impl<F, M, E: Encode<F, M>> Encode<F, ListMarker<M>> for Vec<E>`: another marker, so no
// overlap
impl Encode<Groto, BytesMarker> for Vec<u8> {
  fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    <[u8] as Encode<Groto, BytesMarker>>::encoded_len(self, cx)
  }
  fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    <[u8] as Encode<Groto, BytesMarker>>::encode(self, out, cx)
  }
}
impl<'de> Decode<'de, Groto, BytesMarker> for Vec<u8> {
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    <BytesMarker as Leaf<Groto>>::decode_ref(r, cx).map(<[u8]>::to_vec)
  }
}
/// `&[u8]` is a borrowed list of `u8` too, so every container of `u8` builds itself from it.
impl<F: Flavor> IntoOwnedList<F, u8> for &[u8] {
  fn len(&self) -> usize {
    <[u8]>::len(self)
  }
  fn each_owned(
    &self,
    _: &mut DecodeCx<'_, F>,
    mut push: impl FnMut(u8) -> Result<(), DecodeError>,
  ) -> Result<(), DecodeError> {
    self.iter().try_for_each(|b| push(*b))
  }
}
