//! `#[grost(tag = 1, bytes)] data: Vec<u8>`: the marker names what borrows, so no `Shape` is asked.
use crate::page_groto::Meta;
use traits::{grost::*, groto::*, labelled::*};

#[derive(Debug, PartialEq)]
struct Blob {
  data: Vec<u8>,
}
/// The generator writes the plain type here, not `<BytesMarker as Leaf<Groto>>::Ref<'a>`.
struct BlobRef<'a> {
  data: &'a [u8],
  meta: Option<Meta<'a>>,
}
/// So the borrowed shape stays covariant.
fn shorter<'short>(b: BlobRef<'static>, _: &'short u8) -> BlobRef<'short> {
  b
}

#[test]
fn a_label_decides() {
  let ctx = &Context::default();
  let blob = Blob {
    data: vec![1, 2, 3],
  };
  let (mut bytes, mut list) = (Vec::new(), Vec::new());
  <Vec<u8> as Encode<Groto, BytesMarker>>::encode(
    &blob.data,
    &mut Out { buf: &mut bytes },
    &mut WriteCx { ctx },
  )
  .unwrap();
  assert_eq!(bytes, [3, 1, 2, 3]);
  <Vec<u32> as Encode<Groto, ListMarker<ScalarMarker<u32, Varint>>>>::encode(
    &vec![1, 2, 3],
    &mut Out { buf: &mut list },
    &mut WriteCx { ctx },
  )
  .unwrap();
  assert_eq!(list, [4, 3, 1, 2, 3]);
  let mut cx = DecodeCx::<Groto> {
    ctx,
    budget: 1 << 10,
  };
  let r = BlobRef {
    data: <BytesMarker as Leaf<Groto>>::decode_ref(&mut Reader::new(&bytes), &mut cx).unwrap(),
    meta: None,
  };
  let data: Vec<u8> =
    <&[u8] as IntoOwnedShape<Groto, Vec<u8>>>::to_owned_shape(&r.data, &mut cx).unwrap();
  assert_eq!(Blob { data }, blob);
  let _ = shorter(
    BlobRef {
      data: b"x",
      meta: None,
    },
    &0,
  );
}
