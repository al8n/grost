use core::time::Duration;

use super::*;
use crate::{
  codec::{Decode, Encode},
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeErrorKind, Rejected},
  groto::{
    Context, Groto, Out, Reader,
    encoding::{Fixed32, Fixed64, Varint},
    field::{Head, len, put},
    stream::{StreamIds, list_len, write_list},
  },
  marker::{ListMarker, Repacked, WithPacked, WithWire},
  numbers::Number,
  shape::Encodable,
};

/// Foreign proxy for `core::time::Duration` encoded as signed 64-bit nanoseconds.
struct Nanos;

impl Proxy for Nanos {
  type For = Duration;
  type Repr = i64;

  fn to_repr(value: &Duration) -> i64 {
    i64::try_from(value.as_nanos()).expect("test duration fits i64")
  }

  fn from_repr(repr: i64) -> Result<Duration, Rejected> {
    u64::try_from(repr)
      .map(Duration::from_nanos)
      .map_err(|_| Rejected::new("negative duration"))
  }
}

/// Infallible newtype over `u64`: every bit pattern is valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct UserId(u64);

impl Proxy for UserId {
  type For = Self;
  type Repr = u64;
  const EVERY_PATTERN: bool = true;

  fn to_repr(value: &Self) -> u64 {
    value.0
  }

  fn from_repr(repr: u64) -> Result<Self, Rejected> {
    Ok(Self(repr))
  }
}

crate::leaf!(UserId: Groto);

/// Fallible newtype over `u32`: zero is rejected (`EVERY_PATTERN` stays `false`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Port(u32);

impl Proxy for Port {
  type For = Self;
  type Repr = u32;

  fn to_repr(value: &Self) -> u32 {
    value.0
  }

  fn from_repr(repr: u32) -> Result<Self, Rejected> {
    if repr == 0 {
      Err(Rejected::new("port must be non-zero"))
    } else {
      Ok(Self(repr))
    }
  }
}

crate::leaf!(Port: Groto);

/// Newtype over a picky `Number` (`NonZeroU32`) that claims `Proxy::EVERY_PATTERN = true`:
/// `Number::EVERY_PATTERN` must still be `false` because `Repr::EVERY_PATTERN` is `false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct NonZeroId(core::num::NonZeroU32);

impl Proxy for NonZeroId {
  type For = Self;
  type Repr = core::num::NonZeroU32;
  const EVERY_PATTERN: bool = true;

  fn to_repr(value: &Self) -> core::num::NonZeroU32 {
    value.0
  }

  fn from_repr(repr: core::num::NonZeroU32) -> Result<Self, Rejected> {
    Ok(Self(repr))
  }
}

crate::leaf!(NonZeroId: Groto);

#[test]
fn core_only_proxy_via_and_leaf_vectors() {
  // Verify `EVERY_PATTERN` propagation on `leaf!`.
  assert!(<UserId as Number>::EVERY_PATTERN);
  assert!(!<Port as Number>::EVERY_PATTERN);
  assert!(!<NonZeroId as Number>::EVERY_PATTERN);

  let context = Context::default();

  // 1. Single foreign value (`Duration` via `Nanos`) in default varint (zigzag i64) and `WithWire<Fixed64>`.
  type DefaultI64 = <i64 as Encodable<Groto>>::Single;
  type WireFixed64 = <DefaultI64 as WithWire<Fixed64>>::Out;

  let one = Duration::from_nanos(7);
  // zigzag(7i64) = 14 = 0x0e
  let mut buf = [0_u8; 16];
  let via_ref = Via::<Nanos, _>::by_ref(&one);
  let mut sizes = SizeCx::new(&context);
  let n = <Via<Nanos, &Duration> as Encode<Groto, DefaultI64>>::encoded_len(&via_ref, &mut sizes);
  assert_eq!(n, 1);
  let mut wcx = WriteCx::after(sizes).unwrap();
  let mut out = Out::new(&mut buf[..n]);
  <Via<Nanos, &Duration> as Encode<Groto, DefaultI64>>::encode(&via_ref, &mut out, &mut wcx)
    .unwrap();
  wcx.finish().unwrap();
  assert_eq!(&buf[..n], &[0x0e]);

  let decoded: Via<Nanos, Duration> =
    Decode::<Groto, DefaultI64>::decode(&mut Reader::new(&buf[..n]), &mut DecodeCx::new(&context))
      .unwrap();
  assert_eq!(decoded.into_inner(), one);

  // Refusal: zigzag(-1i64) = 1 = 0x01 -> Rejected at offset 0.
  let err = <Via<Nanos, Duration> as Decode<'_, Groto, DefaultI64>>::decode(
    &mut Reader::new(&[0x01]),
    &mut DecodeCx::new(&context),
  )
  .unwrap_err();
  assert_eq!(err.offset(), 0);
  assert_eq!(
    err.kind(),
    DecodeErrorKind::Rejected(Rejected::new("negative duration"))
  );

  // `WithWire<Fixed64>` on `Via`: 8 little-endian bytes for 7i64.
  let mut sizes = SizeCx::new(&context);
  let n = <Via<Nanos, &Duration> as Encode<Groto, WireFixed64>>::encoded_len(&via_ref, &mut sizes);
  assert_eq!(n, 8);
  let mut wcx = WriteCx::after(sizes).unwrap();
  let mut out = Out::new(&mut buf[..n]);
  <Via<Nanos, &Duration> as Encode<Groto, WireFixed64>>::encode(&via_ref, &mut out, &mut wcx)
    .unwrap();
  wcx.finish().unwrap();
  assert_eq!(&buf[..n], &[7, 0, 0, 0, 0, 0, 0, 0]);
  let decoded: Via<Nanos, Duration> =
    Decode::<Groto, WireFixed64>::decode(&mut Reader::new(&buf[..n]), &mut DecodeCx::new(&context))
      .unwrap();
  assert_eq!(decoded.into_inner(), one);

  // 2. Fixed-length array `[Duration; 2]` encoded via `ListOf` + `ViaItem` (core-only, zero heap)
  //    and decoded via `sinks::decode_array` + `sinks::decode_via`.
  type I64Elem = <i64 as Encodable<Groto>>::Element;
  type ArrMarker = ListMarker<I64Elem>;
  let pair = [Duration::from_nanos(1), Duration::from_nanos(2)];
  let writer = ListOf::<I64Elem, _>::new(ViaItem::<Nanos>::new());
  let mut arr_buf = [0_u8; 32];
  let mut sizes = SizeCx::new(&context);
  let n = writer.len(&pair, &mut sizes);
  // 1 byte outer length (17 = 0x11) + 1 byte count (2) + 8 + 8 = 18 bytes.
  assert_eq!(n, 18);
  let mut wcx = WriteCx::after(sizes).unwrap();
  let mut out = Out::new(&mut arr_buf[..n]);
  writer.write(&pair, &mut out, &mut wcx).unwrap();
  wcx.finish().unwrap();
  assert_eq!(
    &arr_buf[..n],
    &[0x11, 0x02, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0]
  );
  let back: [Duration; 2] = sinks::decode_array::<Groto, I64Elem, _, _, 2>(
    &mut Reader::new(&arr_buf[..n]),
    &mut DecodeCx::new(&context),
    sinks::no_null,
    sinks::decode_via::<Groto, I64Elem, Nanos, _>,
  )
  .unwrap();
  assert_eq!(back, pair);

  // 3. `leaf!` newtypes (`UserId`, `Port`) under default and `WithWire` encodings (core-only).
  type UserIdWireFixed = <<UserId as Encodable<Groto>>::Single as WithWire<Fixed64>>::Out;
  type PortWireFixed = <<Port as Encodable<Groto>>::Single as WithWire<Fixed32>>::Out;
  let uid = UserId(300);
  let mut sizes = SizeCx::new(&context);
  let n = <UserId as Encode<Groto, UserIdWireFixed>>::encoded_len(&uid, &mut sizes);
  assert_eq!(n, 8);
  let mut wcx = WriteCx::after(sizes).unwrap();
  let mut out = Out::new(&mut buf[..n]);
  <UserId as Encode<Groto, UserIdWireFixed>>::encode(&uid, &mut out, &mut wcx).unwrap();
  wcx.finish().unwrap();
  assert_eq!(&buf[..n], &300_u64.to_le_bytes());
  assert_eq!(
    <UserId as Decode<'_, Groto, UserIdWireFixed>>::decode(
      &mut Reader::new(&buf[..n]),
      &mut DecodeCx::new(&context),
    ),
    Ok(uid)
  );

  // `Port(0)` is rejected at offset 0.
  let err = <Port as Decode<'_, Groto, PortWireFixed>>::decode(
    &mut Reader::new(&[0, 0, 0, 0]),
    &mut DecodeCx::new(&context),
  )
  .unwrap_err();
  assert_eq!(err.offset(), 0);
  assert_eq!(
    err.kind(),
    DecodeErrorKind::Rejected(Rejected::new("port must be non-zero"))
  );

  // 4. Streamed field with `ViaItem<Nanos>` (core-only).
  let ids = StreamIds::list::<DefaultI64>(4);
  let via_item = ViaItem::<Nanos>::new();
  let mut sizes = SizeCx::new(&context);
  let n = list_len::<DefaultI64, Duration, [Duration; 2], _>(&ids, &pair, &via_item, &mut sizes);
  // Tag 4 Varint = (4 << 3) | 0 = 0x20. zigzag(1) = 0x02, zigzag(2) = 0x04.
  assert_eq!(n, 4);
  let mut wcx = WriteCx::after(sizes).unwrap();
  let mut out = Out::new(&mut buf[..n]);
  write_list::<DefaultI64, Duration, [Duration; 2], _>(&ids, &pair, &via_item, &mut out, &mut wcx)
    .unwrap();
  wcx.finish().unwrap();
  assert_eq!(&buf[..n], &[0x20, 0x02, 0x20, 0x04]);

  // Single field through `field::len` / `field::put` with `ViaItem<Nanos>`.
  let head = Head::field::<DefaultI64>(4);
  let mut sizes = SizeCx::new(&context);
  let n = len::<DefaultI64, Duration, _>(&head, Some(&one), &via_item, &mut sizes);
  assert_eq!(n, 2);
  let mut wcx = WriteCx::after(sizes).unwrap();
  let mut out = Out::new(&mut buf[..n]);
  put::<DefaultI64, Duration, _>(&head, Some(&one), &via_item, &mut out, &mut wcx).unwrap();
  wcx.finish().unwrap();
  assert_eq!(&buf[..n], &[0x20, 0x0e]);

  // Verify `ArrMarker` has `WithPacked<Varint>` and `Repacked<Varint>` projections.
  type RepackedVarint = <ArrMarker as Repacked<Varint>>::Out;
  type PackedElem = <I64Elem as WithPacked<Varint>>::Out;
  let repacked_writer = ListOf::<PackedElem, _>::new(ViaItem::<Nanos>::new());
  let mut sizes = SizeCx::new(&context);
  let n = repacked_writer.len(&pair, &mut sizes);
  // outer len = 3 (count=2, zigzag(1)=2, zigzag(2)=4) -> [0x03, 0x02, 0x02, 0x04]
  assert_eq!(n, 4);
  let mut wcx = WriteCx::after(sizes).unwrap();
  let mut out = Out::new(&mut buf[..n]);
  repacked_writer.write(&pair, &mut out, &mut wcx).unwrap();
  wcx.finish().unwrap();
  assert_eq!(&buf[..n], &[0x03, 0x02, 0x02, 0x04]);
  // Confirm `RepackedVarint` matches `ListMarker<PackedElem>` by decoding with `RepackedVarint`.
  let ids_repacked: [i64; 2] = Decode::<Groto, RepackedVarint>::decode(
    &mut Reader::new(&buf[..n]),
    &mut DecodeCx::new(&context),
  )
  .unwrap();
  assert_eq!(ids_repacked, [1, 2]);
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod heap_tests {
  use std::{collections::BTreeMap, string::String, vec, vec::Vec};

  use super::*;
  use crate::{
    groto::encoding::{Fixed16, Fixed32, Fixed64, Varint},
    marker::{MapMarker, NullMarker, Repacked, SetMarker, StringMarker, WithPacked, WithWire},
    numbers::Numbers,
    shape::{IntoOwnedShape, Shape},
    testing::{both_ways, read, same, written},
  };

  /// Hand-derived wire vectors and all four shapes for `leaf!` newtypes (`UserId`, `Port`)
  /// including packed lists, nullable lists, `Numbers` views, sets, maps, and `WithWire`/`WithPacked`/`Repacked`.
  #[test]
  fn leaf_newtype_four_shapes_and_options() {
    // 1. Default markers: `UserId` = u64 varint behind tag, 8-byte fixed in packed list.
    //    300 = 0xac 0x02.
    same(UserId(300), &[0xac, 0x02]);
    same(Some(UserId(300)), &[0xac, 0x02]);
    same(
      vec![UserId(1), UserId(300)],
      &[
        0x11, 0x02, 1, 0, 0, 0, 0, 0, 0, 0, 0x2c, 0x01, 0, 0, 0, 0, 0, 0,
      ],
    );
    same(
      vec![Some(UserId(1)), None, Some(UserId(2))],
      &[
        0x1a, 0x07, 0x05, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0,
      ],
    );

    // 2. `Port` (fallible `from_repr`, `EVERY_PATTERN = false`): four shapes + rejection in `Numbers` view!
    same(Port(80), &[0x50]);
    same(
      vec![Port(80), Port(443)],
      &[0x09, 0x02, 80, 0, 0, 0, 0xbb, 0x01, 0, 0],
    );
    // Because `Port::EVERY_PATTERN` is `false`, decoding a `Numbers<'_, Port>` view MUST scan
    // elements and refuse a zero word (`Port(0)`) at offset 2 (first element).
    let bad_ports = [0x09, 0x02, 0, 0, 0, 0, 80, 0, 0, 0];
    let context = Context::default();
    let err = <Vec<Port> as Shape<Groto>>::decode_ref(
      &mut Reader::new(&bad_ports),
      &mut DecodeCx::new(&context),
    )
    .unwrap_err();
    assert_eq!(err.offset(), 2);
    assert_eq!(
      err.kind(),
      DecodeErrorKind::Rejected(Rejected::new("port must be non-zero"))
    );

    // 3. `WithWire<Fixed64>` on `UserId` and `Option<UserId>` (alias + nullable).
    type IdAlias = UserId;
    type IdWire = <<IdAlias as Encodable<Groto>>::Single as WithWire<Fixed64>>::Out;
    type OptIdWire = <<Option<IdAlias> as Encodable<Groto>>::Single as WithWire<Fixed64>>::Out;

    assert_eq!(written::<IdWire, _>(&UserId(7)), &[7, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
      read::<IdWire, UserId>(&[7, 0, 0, 0, 0, 0, 0, 0]),
      Ok(UserId(7))
    );
    assert_eq!(
      written::<OptIdWire, _>(&Some(UserId(7))),
      &[7, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
      read::<OptIdWire, Option<UserId>>(&[7, 0, 0, 0, 0, 0, 0, 0]),
      Ok(Some(UserId(7)))
    );

    // 4. `Repacked<Varint>` on `Vec<UserId>`, `Option<Vec<UserId>>`, `Vec<Option<UserId>>`,
    //    `BTreeSet<UserId>`, and `Numbers<'_, UserId>`.
    type VarintList = <<Vec<UserId> as Encodable<Groto>>::Single as Repacked<Varint>>::Out;
    type OptVarintList =
      <<Option<Vec<UserId>> as Encodable<Groto>>::Single as Repacked<Varint>>::Out;
    type NullableVarintList =
      <<Vec<Option<UserId>> as Encodable<Groto>>::Single as Repacked<Varint>>::Out;
    type VarintSet = <<BTreeSet<UserId> as Encodable<Groto>>::Single as Repacked<Varint>>::Out;

    let ids = vec![UserId(1), UserId(300)];
    // outer len = 4 (count=2, 1, 0xac 0x02) -> [0x04, 0x02, 0x01, 0xac, 0x02]
    let wire_varint = [0x04, 0x02, 0x01, 0xac, 0x02];
    assert_eq!(written::<VarintList, _>(&ids), &wire_varint);
    assert_eq!(
      read::<VarintList, Vec<UserId>>(&wire_varint),
      Ok(ids.clone())
    );
    assert_eq!(
      written::<OptVarintList, _>(&Some(ids.clone())),
      &wire_varint
    );
    assert_eq!(
      read::<OptVarintList, Option<Vec<UserId>>>(&wire_varint),
      Ok(Some(ids.clone()))
    );
    // `Numbers<'_, UserId>` decodes and re-encodes under `VarintList`.
    let view: Numbers<'_, UserId> = Decode::<Groto, VarintList>::decode(
      &mut Reader::new(&wire_varint),
      &mut DecodeCx::new(&context),
    )
    .unwrap();
    assert_eq!(written::<VarintList, _>(&view), &wire_varint);
    let owned: Vec<UserId> = view.to_owned_shape(&mut DecodeCx::new(&context)).unwrap();
    assert_eq!(owned, ids);

    // Nullable varint list: `[Some(1), None, Some(300)]`:
    // header = (3 << 1) | 1 = 0x07, bitmap = 0b101 = 0x05, values = [0x01, 0x00, 0xac, 0x02] -> body = 6 bytes.
    let null_ids = vec![Some(UserId(1)), None, Some(UserId(300))];
    let wire_null = [0x06, 0x07, 0x05, 0x01, 0x00, 0xac, 0x02];
    assert_eq!(written::<NullableVarintList, _>(&null_ids), &wire_null);
    assert_eq!(
      read::<NullableVarintList, Vec<Option<UserId>>>(&wire_null),
      Ok(null_ids)
    );

    // Set repacked as varint: `{UserId(1), UserId(300)}` -> same wire bytes as list.
    let id_set = BTreeSet::from([UserId(1), UserId(300)]);
    assert_eq!(written::<VarintSet, _>(&id_set), &wire_varint);
    assert_eq!(
      read::<VarintSet, BTreeSet<UserId>>(&wire_varint),
      Ok(id_set)
    );

    // 5. `WithPacked<Varint>` on map key (`u16`) and value (`u32`) explicitly.
    type KeyVarint = <<u16 as Encodable<Groto>>::Element as WithPacked<Varint>>::Out;
    type ValVarint = <<u32 as Encodable<Groto>>::Element as WithPacked<Varint>>::Out;
    type MapVarint = MapMarker<KeyVarint, ValVarint>;
    type KeyFixed16 = <<u16 as Encodable<Groto>>::Element as WithPacked<Fixed16>>::Out;
    type ValFixed32 = <<u32 as Encodable<Groto>>::Element as WithPacked<Fixed32>>::Out;
    let _ = PhantomData::<MapMarker<KeyFixed16, ValFixed32>>;

    let map = BTreeMap::from([(1_u16, 300_u32)]);
    // body: count=1, key=0x01, val=0xac 0x02 -> 4 bytes.
    assert_eq!(
      written::<MapVarint, _>(&map),
      &[0x04, 0x01, 0x01, 0xac, 0x02]
    );
    assert_eq!(
      read::<MapVarint, BTreeMap<u16, u32>>(&[0x04, 0x01, 0x01, 0xac, 0x02]),
      Ok(map)
    );
  }

  /// Nested labels around `as = Nanos`: `list(list(as = Nanos))`, `list(nullable(as = Nanos))`,
  /// `set(as = Nanos)`, and `map(value(as = Nanos))` + `map(value(list(as = Nanos)))`.
  #[test]
  fn nested_foreign_writers_and_sinks() {
    let context = Context::default();
    type I64Elem = <i64 as Encodable<Groto>>::Element;
    type I64Varint = <I64Elem as WithPacked<Varint>>::Out;

    // 1. `list(list(as = Nanos))` with `packed = varint` inside: `[[1ns, 2ns], []]`.
    //    Inner [1, 2]: [0x03, 0x02, 0x02, 0x04] (4 bytes)
    //    Inner []:     [0x01, 0x00]             (2 bytes)
    //    Outer body:   count=0x02 + 4 + 2 = 7 bytes -> [0x07, 0x02, 0x03, 0x02, 0x02, 0x04, 0x01, 0x00]
    let nested = vec![
      vec![Duration::from_nanos(1), Duration::from_nanos(2)],
      vec![],
    ];
    let outer_writer =
      ListOf::<ListMarker<I64Varint>, _>::new(ListOf::<I64Varint, _>::new(ViaItem::<Nanos>::new()));
    let wire = both_ways(
      |cx| outer_writer.len(&nested, cx),
      |out, cx| outer_writer.write(&nested, out, cx),
    );
    assert_eq!(wire, &[0x07, 0x02, 0x03, 0x02, 0x02, 0x04, 0x01, 0x00]);

    let decoded: Vec<Vec<Duration>> = sinks::decode_vec::<Groto, ListMarker<I64Varint>, _, _>(
      &mut Reader::new(&wire),
      &mut DecodeCx::new(&context),
      sinks::no_null,
      |r, cx| {
        sinks::decode_vec::<Groto, I64Varint, _, _>(
          r,
          cx,
          sinks::no_null,
          sinks::decode_via::<Groto, I64Varint, Nanos, _>,
        )
      },
    )
    .unwrap();
    assert_eq!(decoded, nested);

    // Rejection deep inside `list(list(as = Nanos))` reports exact byte offset!
    // Put zigzag(-1) = 0x01 as second element of first inner list (byte index 5).
    let bad_nested = [0x07, 0x02, 0x03, 0x02, 0x02, 0x01, 0x01, 0x00];
    let err = sinks::decode_vec::<Groto, ListMarker<I64Varint>, _, _>(
      &mut Reader::new(&bad_nested),
      &mut DecodeCx::new(&context),
      sinks::no_null,
      |r, cx| {
        sinks::decode_vec::<Groto, I64Varint, _, _>(
          r,
          cx,
          sinks::no_null,
          sinks::decode_via::<Groto, I64Varint, Nanos, _>,
        )
      },
    )
    .unwrap_err();
    assert_eq!(err.offset(), 5);
    assert_eq!(
      err.kind(),
      DecodeErrorKind::Rejected(Rejected::new("negative duration"))
    );

    // 2. `list(nullable(as = Nanos))`: `[Some(1ns), None, Some(2ns)]` under varint.
    //    header = (3 << 1) | 1 = 0x07, bitmap = 0x05, values = [0x02, 0x00, 0x04] -> body 5 bytes.
    let nullable_list = vec![
      Some(Duration::from_nanos(1)),
      None,
      Some(Duration::from_nanos(2)),
    ];
    let null_writer = ListOf::<NullMarker<I64Varint>, _>::new(NullableOf::<I64Varint, _>::new(
      ViaItem::<Nanos>::new(),
    ));
    let wire_null = both_ways(
      |cx| null_writer.len(&nullable_list, cx),
      |out, cx| null_writer.write(&nullable_list, out, cx),
    );
    assert_eq!(wire_null, &[0x05, 0x07, 0x05, 0x02, 0x00, 0x04]);

    let back_null: Vec<Option<Duration>> = sinks::decode_vec::<Groto, NullMarker<I64Varint>, _, _>(
      &mut Reader::new(&wire_null),
      &mut DecodeCx::new(&context),
      sinks::some_none,
      |r, cx| sinks::decode_option(r, cx, sinks::decode_via::<Groto, I64Varint, Nanos, _>),
    )
    .unwrap();
    assert_eq!(back_null, nullable_list);

    // 3. `set(as = Nanos)` via `SetOf`: `{1ns, 2ns}` under varint -> [0x03, 0x02, 0x02, 0x04].
    let dur_set = BTreeSet::from([Duration::from_nanos(1), Duration::from_nanos(2)]);
    let set_writer = SetOf::<I64Varint, _>::new(ViaItem::<Nanos>::new());
    let wire_set = both_ways(
      |cx| set_writer.len(&dur_set, cx),
      |out, cx| set_writer.write(&dur_set, out, cx),
    );
    assert_eq!(wire_set, &[0x03, 0x02, 0x02, 0x04]);
    let back_set = sinks::decode_btree_set::<Groto, I64Varint, Duration>(
      &mut Reader::new(&wire_set),
      &mut DecodeCx::new(&context),
      sinks::no_null,
      sinks::decode_via::<Groto, I64Varint, Nanos, _>,
    )
    .unwrap();
    assert_eq!(back_set, dur_set);

    // 4. `map(value(as = Nanos))` and `map(value(list(as = Nanos)))`:
    let map = BTreeMap::from([(String::from("t"), Duration::from_nanos(7))]);
    let map_writer = MapOf::<StringMarker, I64Varint, _>::new(ViaItem::<Nanos>::new());
    let wire_map = both_ways(
      |cx| map_writer.len(&map, cx),
      |out, cx| map_writer.write(&map, out, cx),
    );
    // body: count=1, key=[1, b't'], val=[0x0e] -> 4 bytes.
    assert_eq!(wire_map, &[0x04, 0x01, 0x01, b't', 0x0e]);

    let back_map = sinks::decode_btree_map::<Groto, StringMarker, I64Varint, String, Duration>(
      &mut Reader::new(&wire_map),
      &mut DecodeCx::new(&context),
      <String as Decode<'_, Groto, StringMarker>>::decode,
      sinks::no_null,
      sinks::decode_via::<Groto, I64Varint, Nanos, _>,
    )
    .unwrap();
    assert_eq!(back_map, map);

    // Borrowed map view (`Vec<(&str, i64)>`) holds the repr's borrowed form (`i64`), then converts.
    let borrowed_map = sinks::decode_map_vec::<Groto, StringMarker, I64Varint, &str, i64, _>(
      &mut Reader::new(&wire_map),
      &mut DecodeCx::new(&context),
      <&str as Decode<'_, Groto, StringMarker>>::decode,
      sinks::no_null,
      <i64 as Decode<'_, Groto, I64Varint>>::decode,
    )
    .unwrap();
    assert_eq!(borrowed_map, vec![("t", 7_i64)]);
    let converted: BTreeMap<String, Duration> = borrowed_map
      .into_iter()
      .map(|(k, v)| Ok((String::from(k), Nanos::from_repr(v)?)))
      .collect::<Result<_, Rejected>>()
      .unwrap();
    assert_eq!(converted, map);

    // `map(value(list(as = Nanos)))`: `{"a": [1ns, 2ns]}`.
    let nested_map = BTreeMap::from([(
      String::from("a"),
      vec![Duration::from_nanos(1), Duration::from_nanos(2)],
    )]);
    let nested_map_writer =
      MapOf::<StringMarker, ListMarker<I64Varint>, _>::new(ListOf::<I64Varint, _>::new(ViaItem::<
        Nanos,
      >::new(
      )));
    let wire_nested_map = both_ways(
      |cx| nested_map_writer.len(&nested_map, cx),
      |out, cx| nested_map_writer.write(&nested_map, out, cx),
    );
    // body: count=1, key=[1, b'a'], val=[0x03, 0x02, 0x02, 0x04] -> 7 bytes.
    assert_eq!(
      wire_nested_map,
      &[0x07, 0x01, 0x01, b'a', 0x03, 0x02, 0x02, 0x04]
    );
    let back_nested_map =
      sinks::decode_btree_map::<Groto, StringMarker, ListMarker<I64Varint>, String, Vec<Duration>>(
        &mut Reader::new(&wire_nested_map),
        &mut DecodeCx::new(&context),
        <String as Decode<'_, Groto, StringMarker>>::decode,
        sinks::no_null,
        |r, cx| {
          sinks::decode_vec::<Groto, I64Varint, _, _>(
            r,
            cx,
            sinks::no_null,
            sinks::decode_via::<Groto, I64Varint, Nanos, _>,
          )
        },
      )
      .unwrap();
    assert_eq!(back_nested_map, nested_map);

    // Verify `MapMarker<StringMarker, I64Varint>` is unused-free with `SetMarker<I64Varint>` check.
    let _ = PhantomData::<(SetMarker<I64Varint>, MapMarker<StringMarker, I64Varint>)>;

    // 5. `Via::merge` and `Via::partial_merge` on a merging container `Repr` (`Vec<u32>`).
    #[derive(Debug, PartialEq, Eq)]
    struct Bucket(Vec<u32>);

    struct AsBucket;

    impl Proxy for AsBucket {
      type For = Bucket;
      type Repr = Vec<u32>;

      fn to_repr(value: &Bucket) -> Vec<u32> {
        value.0.clone()
      }

      fn from_repr(repr: Vec<u32>) -> Result<Bucket, Rejected> {
        if repr.contains(&0) {
          Err(Rejected::new("zero entry"))
        } else {
          Ok(Bucket(repr))
        }
      }
    }

    type BucketList = <Vec<u32> as Encodable<Groto>>::Single;
    let first_wire = written::<BucketList, _>(&vec![1_u32]);
    let second_wire = written::<BucketList, _>(&vec![2_u32]);
    let first: Via<AsBucket, Bucket> = Decode::<Groto, BucketList>::decode(
      &mut Reader::new(&first_wire),
      &mut DecodeCx::new(&context),
    )
    .unwrap();
    let merged = <Via<AsBucket, Bucket> as Decode<'_, Groto, BucketList>>::merge(
      first,
      &mut Reader::new(&second_wire),
      &mut DecodeCx::new(&context),
    )
    .unwrap();
    assert_eq!(merged.into_inner(), Bucket(vec![1, 2]));

    let first_p: Via<AsBucket, Bucket> = PartialDecode::<Groto, BucketList>::partial_decode(
      &mut Reader::new(&first_wire),
      &(),
      &mut DecodeCx::new(&context),
    )
    .unwrap();
    let merged_p = <Via<AsBucket, Bucket> as PartialDecode<'_, Groto, BucketList>>::partial_merge(
      first_p,
      &mut Reader::new(&second_wire),
      &(),
      &mut DecodeCx::new(&context),
    )
    .unwrap();
    assert_eq!(merged_p.into_inner(), Bucket(vec![1, 2]));

    // Under `std`, also exercise `sinks::decode_hash_map` with `ViaItem<Nanos>`.
    #[cfg(feature = "std")]
    {
      let hm: std::collections::HashMap<String, Duration> =
        sinks::decode_hash_map::<Groto, StringMarker, I64Varint, String, Duration, _>(
          &mut Reader::new(&wire_map),
          &mut DecodeCx::new(&context),
          <String as Decode<'_, Groto, StringMarker>>::decode,
          sinks::no_null,
          sinks::decode_via::<Groto, I64Varint, Nanos, _>,
        )
        .unwrap();
      assert_eq!(hm.get("t"), Some(&Duration::from_nanos(7)));
      assert_eq!(hm.len(), 1);
    }
  }
}
