//! A list of numbers that came as one record for each element. With a heap the view holds the
//! numbers, and without one it walks the records. No test here needs the heap for its own sake.

use core::fmt::{self, Debug, Write};

use crate::{
  codec::{Decode, Encode},
  context::{Common, DecodeCx, DuplicateFieldPolicy, WriteCx},
  error::{DecodeError, DecodeErrorKind},
  groto::{
    Context, Groto, Out, Reader,
    encoding::{Fixed32, Varint},
    field::{list_form, read_fields},
    stream::{StreamIds, write_list},
  },
  limits::Limits,
  marker::{ListMarker, NullMarker, ScalarMarker, Wire},
  numbers::{Number, NumberItem, Numbers},
};

type Fixed = ScalarMarker<u32, Fixed32>;
type Varints = ScalarMarker<u32, Varint>;

const HEAP: bool = cfg!(feature = "std") || cfg!(feature = "alloc");

/// Reads a body in which tag 3 is a list, with elements `S` in records of their own and `P` in a
/// packed record. Every other record is skipped.
fn read<'de, S, P, E>(body: &'de [u8], common: Common) -> Result<Numbers<'de, E>, Refusal>
where
  S: Wire<Groto>,
  P: Wire<Groto>,
  E: NumberItem + Decode<'de, Groto, S> + Decode<'de, Groto, P>,
{
  let context = Context::default().with_common(common);
  let mut cx = DecodeCx::new(&context);
  let mut list = None;
  read_list::<S, P, E>(body, &mut list, &mut cx).map_err(|error| (error.kind(), error.offset()))?;
  Ok(list.expect("a record of the list"))
}

/// The same, into a list that may be there already.
fn read_list<'de, S, P, E>(
  body: &'de [u8],
  list: &mut Option<Numbers<'de, E>>,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<(), DecodeError>
where
  S: Wire<Groto>,
  P: Wire<Groto>,
  E: NumberItem + Decode<'de, Groto, S> + Decode<'de, Groto, P>,
{
  let ids = StreamIds::list::<S>(3);
  read_fields::<1, _>(
    &mut Reader::new(body),
    cx,
    |key| {
      let form = list_form::<S>(key).filter(|_| key.tag() == 3);
      form.map(|form| (0_u32, form))
    },
    |_, record| record.list::<ListMarker<P>, S, _, E>(&ids, list),
  )
}

type Refusal = (DecodeErrorKind, usize);

fn policy(duplicates: DuplicateFieldPolicy) -> Common {
  Common::default().with_duplicates(duplicates)
}

fn within(memory: usize) -> Common {
  Common::default().with_limits(Limits::DEFAULT.with_element_memory(memory))
}

/// `Debug` says `text`. It is compared as it is written, so that this needs no heap.
#[track_caller]
fn prints(value: &dyn Debug, text: &str) {
  struct Rest<'t>(&'t str);
  impl Write for Rest<'_> {
    fn write_str(&mut self, part: &str) -> fmt::Result {
      self.0 = self.0.strip_prefix(part).ok_or(fmt::Error)?;
      Ok(())
    }
  }
  let mut rest = Rest(text);
  assert!(
    write!(rest, "{value:?}").is_ok(),
    "what is left of {text}: {}",
    rest.0
  );
  assert_eq!(rest.0, "");
}

/// The elements 1, null and 300, with a record of another field between the first two.
const STREAM: &[u8] = &[0x18, 0x01, 0x08, 0x09, 0x1f, 0x02, 0x00, 0x18, 0xac, 0x02];

#[test]
fn the_view_of_a_stream() {
  type Nullable = NullMarker<Varints>;
  let view = read::<Nullable, NullMarker<Fixed>, Option<u32>>(STREAM, Common::default()).unwrap();
  let list = [Some(1), None, Some(300)];
  assert_eq!(view.len(), 3);
  assert_eq!(view.is_indexed(), HEAP);
  for (i, item) in list.into_iter().enumerate() {
    assert_eq!(view.get(i), Some(item), "element {i}");
  }
  assert_eq!(view.get(3), None);
  assert!(view.iter().eq(list));
  assert!(view.parts().is_none());

  prints(&view, "[Some(1), None, Some(300)]");
  let mut left = view.iter();
  assert_eq!(left.next(), Some(Some(1)));
  prints(&left, "[None, Some(300)]");

  // As a stream again, without the record of the other field.
  let context = Context::default();
  let ids = StreamIds::list::<Nullable>(3);
  let mut memory = [0; 16];
  let mut out = Out::new(&mut memory);
  write_list::<Nullable, Option<u32>, _, _>(
    &ids,
    &view,
    &crate::codec::Whole,
    &mut out,
    &mut WriteCx::new(&context),
  )
  .unwrap();
  assert_eq!(
    out.finish(),
    [0x18, 0x01, 0x1f, 0x02, 0x00, 0x18, 0xac, 0x02]
  );

  // And in one piece.
  let mut memory = [0; 16];
  let mut out = Out::new(&mut memory);
  <Numbers<'_, Option<u32>> as Encode<Groto, ListMarker<NullMarker<Fixed>>>>::encode(
    &view,
    &mut out,
    &mut WriteCx::new(&context),
  )
  .unwrap();
  assert_eq!(
    out.finish(),
    [0x0e, 0x07, 0b101, 1, 0, 0, 0, 0, 0, 0, 0, 0x2c, 0x01, 0, 0]
  );
}

/// The view walks by the encoding of an element in a record of its own: a zigzag-coded varint for a
/// signed number, and its bytes for a fixed width.
#[test]
fn each_encoding_of_an_element() {
  let body = [0x18, 0x01, 0x18, 0x02, 0x18, 0xd7, 0x04];
  type Signed = ScalarMarker<i32, Varint>;
  let view = read::<Signed, ScalarMarker<i32, Fixed32>, i32>(&body, Common::default()).unwrap();
  assert!(view.iter().eq([-1, 1, -300]));

  let body = [0x1d, 1, 0, 0, 0, 0x1d, 0x2c, 0x01, 0, 0];
  let view = read::<Fixed, Fixed, u32>(&body, Common::default()).unwrap();
  assert!(view.iter().eq([1, 300]));
}

/// A number whose raw value is wider than the bytes that its elements stand in.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Wide(u32);

impl Number for Wide {
  type Raw = u64;

  fn from_raw(raw: u64) -> Option<Self> {
    u32::try_from(raw).ok().map(Self)
  }
}

impl<'de> Decode<'de, Groto, Fixed> for Wide {
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    <u32 as Decode<'de, Groto, Fixed>>::decode(r, cx).map(Self)
  }

  fn merge(self, r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    <Self as Decode<'de, Groto, Fixed>>::decode(r, cx)
  }
}

impl<'de> Decode<'de, Groto, Varints> for Wide {
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    <u32 as Decode<'de, Groto, Varints>>::decode(r, cx).map(Self)
  }

  fn merge(self, r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    <Self as Decode<'de, Groto, Varints>>::decode(r, cx)
  }
}

/// What the view cannot walk it does not show, and never as another number.
#[test]
fn an_element_of_another_width() {
  let body = [0x1d, 1, 0, 0, 0, 0x1d, 2, 0, 0, 0];
  let view = read::<Fixed, Varints, Wide>(&body, Common::default()).unwrap();
  assert_eq!(view.len(), 2);
  if HEAP {
    assert!(view.iter().eq([Wide(1), Wide(2)]));
  } else {
    assert_eq!(view.get(0), None);
    assert_eq!(view.iter().next(), None);
  }
}

/// A packed record and elements add up with a heap, and nowhere without one.
#[test]
fn a_stream_and_a_packed_record() {
  let merge = policy(DuplicateFieldPolicy::ProtobufMerge);
  const PACKED: [u8; 7] = [0x1b, 0x05, 0x01, 2, 0, 0, 0];
  let element_behind = [0x1b, 0x05, 0x01, 2, 0, 0, 0, 0x18, 3];
  let element_before = [0x18, 1, 0x1b, 0x05, 0x01, 2, 0, 0, 0];
  let two_packed = [0x1b, 0x05, 0x01, 2, 0, 0, 0, 0x1b, 0x05, 0x01, 2, 0, 0, 0];
  for (body, list, at) in [
    (&element_behind[..], [2, 3], PACKED.len()),
    (&element_before, [1, 2], 2),
    (&two_packed, [2, 2], PACKED.len()),
  ] {
    let said = read::<Varints, Fixed, u32>(body, merge);
    if HEAP {
      assert!(said.unwrap().iter().eq(list));
    } else {
      assert_eq!(said.err(), Some((DecodeErrorKind::MixedDelivery, at)));
    }
  }
}

/// Under `LastWins` the list starts again, and holds nothing of the records before.
#[test]
fn a_list_that_starts_again() {
  let last = policy(DuplicateFieldPolicy::LastWins);
  let body = [0x18, 1, 0x1b, 0x05, 0x01, 2, 0, 0, 0, 0x18, 3];
  let view = read::<Varints, Fixed, u32>(&body, last).unwrap();
  assert_eq!(view.len(), 1);
  assert!(view.iter().eq([3]));

  let view = read::<Varints, Fixed, u32>(&body[..9], last).unwrap();
  assert!(view.iter().eq([2]));
  assert!(view.as_packed().is_some());
}

/// A stream costs what the vector takes, and a packed record that is added to is charged in full.
/// Without a heap nothing is charged.
#[test]
fn what_is_charged() {
  let stream = [0x18, 7, 0x18, 7, 0x18, 7];
  let cost = if HEAP { 12 } else { 0 };
  assert!(read::<Varints, Fixed, u32>(&stream, within(cost)).is_ok());
  if HEAP {
    let refused = read::<Varints, Fixed, u32>(&stream, within(11)).err();
    assert_eq!(refused, Some((DecodeErrorKind::MemoryLimit, 4)));
  }

  // 1,000 numbers in one record, and one more.
  let mut body = [0; 4_007];
  body[..5].copy_from_slice(&[0x1b, 0xa2, 0x1f, 0xe8, 0x07]);
  body[4_005..].copy_from_slice(&[0x18, 7]);
  if HEAP {
    let merge = |memory| within(memory).with_duplicates(DuplicateFieldPolicy::ProtobufMerge);
    let view = read::<Varints, Fixed, u32>(&body, merge(4_004)).unwrap();
    assert_eq!(view.len(), 1_001);
    let refused = read::<Varints, Fixed, u32>(&body, merge(4_003)).err();
    assert_eq!(refused, Some((DecodeErrorKind::MemoryLimit, 4_005)));
  }
}

/// A second body of a message goes on with the list that the first one gave.
#[test]
fn a_list_that_goes_on() {
  let common = policy(DuplicateFieldPolicy::ProtobufMerge);
  let context = Context::default().with_common(common);
  for body in [&[0x18, 1][..], &[0x1b, 0x05, 0x01, 1, 0, 0, 0]] {
    let mut list = Some(read::<Varints, Fixed, u32>(body, common).unwrap());
    let grown =
      read_list::<Varints, Fixed, u32>(&[0x18, 2], &mut list, &mut DecodeCx::new(&context));
    if HEAP {
      assert_eq!(grown, Ok(()));
      assert!(list.unwrap().iter().eq([1, 2]));
    } else {
      let refused = DecodeError::new(DecodeErrorKind::MixedDelivery, 0);
      assert_eq!(grown, Err(refused));
    }
  }
}
