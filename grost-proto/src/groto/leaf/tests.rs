use DecodeErrorKind::{
  IntegerOverflow, InvalidBool, InvalidChar, InvalidUtf8, OverlongVarint, UnexpectedEnd,
  UnknownEnumValue,
};
use core::{
  fmt::Debug,
  num::{
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroU8, NonZeroU16, NonZeroU32,
    NonZeroU64, NonZeroU128,
  },
};
#[cfg(target_has_atomic = "ptr")]
use std::sync::Arc;
use std::{borrow::Cow, boxed::Box, rc::Rc, string::String, vec, vec::Vec};

#[cfg(target_pointer_width = "32")]
use packvec::typenum::U4 as Word;
#[cfg(target_pointer_width = "64")]
use packvec::typenum::U8 as Word;
use packvec::{Bytes, BytesMut, Utf8Bytes, Utf8BytesMut, Utf8BytesN, Utf8Vec};

use crate::{
  codec::{Decode, Encode},
  context::DecodeCx,
  enumeration::Enum,
  error::{DecodeError, DecodeErrorKind, Rejected},
  groto::{
    Context, Groto, Reader,
    encoding::{Fixed8, Fixed16, Fixed32, Fixed64, Fixed128, Fixed256, Varint},
  },
  marker::{BytesMarker, Leaf, ListMarker, NullMarker, ScalarMarker, StringMarker},
  numbers::Numbers,
  shape::{Encodable, IntoOwnedShape, Shape},
  testing::{Single, borrow, read, read_within, refused, same, written, written_part},
};

type Element<T> = <T as Encodable<Groto>>::Element;

/// Every row behind an identifier and in a packed list.
#[track_caller]
fn limits<T>(value: T, single: &[u8], element: &[u8])
where
  T: Shape<Groto> + PartialEq + Debug + Copy + 'static,
{
  same(value, single);
  assert_eq!(written::<Element<T>, T>(&value), element);
  assert_eq!(read::<Element<T>, T>(element), Ok(value));
}

#[test]
fn each_scalar_at_its_limits() {
  limits(false, &[0x00], &[0x00]);
  limits(true, &[0x01], &[0x01]);
  limits(u8::MAX, &[0xff, 0x01], &[0xff]);
  limits(i8::MIN, &[0xff, 0x01], &[0x80]);
  limits(i8::MAX, &[0xfe, 0x01], &[0x7f]);
  limits(u16::MAX, &[0xff, 0xff, 0x03], &[0xff, 0xff]);
  limits(i16::MIN, &[0xff, 0xff, 0x03], &[0x00, 0x80]);
  limits(300_u32, &[0xac, 0x02], &[0x2c, 0x01, 0, 0]);
  limits(u32::MAX, &[0xff, 0xff, 0xff, 0xff, 0x0f], &[0xff; 4]);
  limits(-5_i32, &[0x09], &[0xfb, 0xff, 0xff, 0xff]);
  limits(i32::MIN, &[0xff, 0xff, 0xff, 0xff, 0x0f], &[0, 0, 0, 0x80]);
  limits(
    i32::MAX,
    &[0xfe, 0xff, 0xff, 0xff, 0x0f],
    &[0xff, 0xff, 0xff, 0x7f],
  );
  let ten = [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01];
  limits(u64::MAX, &ten, &[0xff; 8]);
  limits(i64::MIN, &ten, &[0, 0, 0, 0, 0, 0, 0, 0x80]);
  limits(
    i64::MAX,
    &[0xfe, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01],
    &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f],
  );
  let mut one = [0; 16];
  one[0] = 1;
  limits(1_u128, &one, &one);
  limits(-1_i128, &[0xff; 16], &[0xff; 16]);
  let mut least = [0; 16];
  least[15] = 0x80;
  limits(i128::MIN, &least, &least);
  limits(1.5_f32, &[0, 0, 0xc0, 0x3f], &[0, 0, 0xc0, 0x3f]);
  limits(-0.0_f32, &[0, 0, 0, 0x80], &[0, 0, 0, 0x80]);
  let half = [0, 0, 0, 0, 0, 0, 0xf8, 0x3f];
  limits(1.5_f64, &half, &half);
  limits('A', &[0x41], &[0x41]);
  limits('\u{d7ff}', &[0xff, 0xaf, 0x03], &[0xff, 0xaf, 0x03]);
  limits('\u{e000}', &[0x80, 0xc0, 0x03], &[0x80, 0xc0, 0x03]);
  limits('\u{10ffff}', &[0xff, 0xff, 0x43], &[0xff, 0xff, 0x43]);
}

/// A NaN equals nothing, so its bits are compared.
#[test]
fn a_nan_keeps_its_bits() {
  let bytes = [0x01, 0, 0xc0, 0x7f];
  let nan = f32::from_bits(0x7fc0_0001);
  assert_eq!(written::<Single<f32>, f32>(&nan), bytes);
  assert_eq!(written::<Element<f32>, f32>(&nan), bytes);
  assert_eq!(
    read::<Single<f32>, f32>(&bytes).map(f32::to_bits),
    Ok(nan.to_bits())
  );
  assert_eq!(
    borrow::<f32>(&bytes, 0).map(f32::to_bits),
    Ok(nan.to_bits())
  );

  let bytes = [0x01, 0, 0, 0, 0, 0, 0xf8, 0x7f];
  let nan = f64::from_bits(0x7ff8_0000_0000_0001);
  assert_eq!(written::<Single<f64>, f64>(&nan), bytes);
  assert_eq!(written::<Element<f64>, f64>(&nan), bytes);
  assert_eq!(
    read::<Single<f64>, f64>(&bytes).map(f64::to_bits),
    Ok(nan.to_bits())
  );
  assert_eq!(
    borrow::<f64>(&bytes, 0).map(f64::to_bits),
    Ok(nan.to_bits())
  );
}

#[test]
fn scalars_that_are_refused() {
  assert_eq!(refused::<bool>(&[0x02]), (InvalidBool, 0));
  assert_eq!(read::<Element<bool>, bool>(&[0x02]), Err((InvalidBool, 0)));
  assert_eq!(refused::<bool>(&[0x80, 0x00]), (OverlongVarint, 0));
  assert_eq!(refused::<u8>(&[0x80, 0x02]), (IntegerOverflow, 0));
  assert_eq!(refused::<i8>(&[0x80, 0x02]), (IntegerOverflow, 0));
  assert_eq!(refused::<u16>(&[0x80, 0x80, 0x04]), (IntegerOverflow, 0));
  assert_eq!(refused::<i16>(&[0x80, 0x80, 0x04]), (IntegerOverflow, 0));
  let above = [0x80, 0x80, 0x80, 0x80, 0x10];
  assert_eq!(refused::<u32>(&above), (IntegerOverflow, 0));
  assert_eq!(refused::<i32>(&above), (IntegerOverflow, 0));
  let above = [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02];
  assert_eq!(refused::<u64>(&above), (IntegerOverflow, 0));
  assert_eq!(
    read::<Element<u32>, u32>(&[0x2c, 0x01, 0x00]),
    Err((UnexpectedEnd, 0))
  );
  assert_eq!(
    read::<ScalarMarker<u16, Varint>, u16>(&[0x80, 0x80, 0x04]),
    Err((IntegerOverflow, 0))
  );
  assert_eq!(refused::<u128>(&[0x01]), (UnexpectedEnd, 0));
  assert_eq!(refused::<char>(&[0x80, 0xb0, 0x03]), (InvalidChar, 0));
  assert_eq!(refused::<char>(&[0x80, 0x80, 0x44]), (InvalidChar, 0));
  assert_eq!(
    read::<Element<char>, char>(&[0x80, 0x80, 0x80, 0x80, 0x10]),
    Err((IntegerOverflow, 0))
  );
}

/// The encodings that a schema can choose.
#[test]
fn more_encodings() {
  #[track_caller]
  fn each<M, T>(value: T, bytes: &[u8])
  where
    M: for<'a> Leaf<Groto, Ref<'a> = T> + 'static,
    T: Encode<Groto, M> + for<'de> Decode<'de, Groto, M> + PartialEq + Debug + Copy,
  {
    assert_eq!(written::<M, T>(&value), bytes);
    assert_eq!(read::<M, T>(bytes), Ok(value));
    let context = Context::default();
    let borrowed = M::decode_ref(&mut Reader::new(bytes), &mut DecodeCx::new(&context));
    assert_eq!(borrowed, Ok(value));
  }
  each::<ScalarMarker<u32, Fixed32>, _>(300_u32, &[0x2c, 0x01, 0, 0]);
  each::<ScalarMarker<i32, Fixed32>, _>(-5_i32, &[0xfb, 0xff, 0xff, 0xff]);
  each::<ScalarMarker<u64, Fixed64>, _>(1_000_u64, &[0xe8, 0x03, 0, 0, 0, 0, 0, 0]);
  each::<ScalarMarker<i64, Fixed64>, _>(-2_i64, &[0xfe, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
  each::<ScalarMarker<u16, Varint>, _>(300_u16, &[0xac, 0x02]);
  each::<ScalarMarker<i32, Varint>, _>(-5_i32, &[0x09]);
  each::<ScalarMarker<u64, Varint>, _>(1_u64 << 32, &[0x80, 0x80, 0x80, 0x80, 0x10]);
  each::<ScalarMarker<u8, Fixed8>, _>(7_u8, &[0x07]);
  each::<ScalarMarker<i16, Fixed16>, _>(-2_i16, &[0xfe, 0xff]);
}

/// A `NonZero` is written as its integer is, and a zero is refused.
#[test]
fn a_non_zero_is_its_integer() {
  limits(
    NonZeroU32::new(300).unwrap(),
    &[0xac, 0x02],
    &[0x2c, 0x01, 0, 0],
  );
  let zero = DecodeErrorKind::Rejected(Rejected::new("zero"));
  assert_eq!(refused::<NonZeroU32>(&[0x00]), (zero, 0));
  assert_eq!(
    read::<Element<NonZeroU32>, NonZeroU32>(&[0; 4]),
    Err((zero, 0))
  );

  limits(NonZeroU8::MAX, &[0xff, 0x01], &[0xff]);
  limits(NonZeroU16::MAX, &[0xff, 0xff, 0x03], &[0xff, 0xff]);
  limits(NonZeroU64::MIN, &[0x01], &[1, 0, 0, 0, 0, 0, 0, 0]);
  limits(NonZeroI8::MIN, &[0xff, 0x01], &[0x80]);
  limits(NonZeroI16::MIN, &[0xff, 0xff, 0x03], &[0x00, 0x80]);
  limits(
    NonZeroI32::new(-5).unwrap(),
    &[0x09],
    &[0xfb, 0xff, 0xff, 0xff],
  );
  limits(
    NonZeroI64::new(-2).unwrap(),
    &[0x03],
    &[0xfe, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
  );
  let mut one = [0; 16];
  one[0] = 1;
  limits(NonZeroU128::MIN, &one, &one);
  limits(NonZeroI128::new(-1).unwrap(), &[0xff; 16], &[0xff; 16]);
  assert_eq!(refused::<NonZeroU128>(&[0; 16]), (zero, 0));
  assert_eq!(refused::<NonZeroI8>(&[0x80, 0x02]), (IntegerOverflow, 0));
}

/// A list of each number, and every prefix of it, which is refused.
#[track_caller]
fn list<T>(value: Vec<T>, bytes: &[u8])
where
  T: Shape<Groto> + PartialEq + Debug + Clone + 'static,
{
  same::<Vec<T>>(value, bytes);
  for end in 0..bytes.len() {
    refused::<Vec<T>>(&bytes[..end]);
  }
}

#[test]
fn lists_of_scalars() {
  list(vec![-2_i16, 2], &[0x05, 0x02, 0xfe, 0xff, 0x02, 0x00]);
  list(
    vec![Some(true), None, Some(false)],
    &[0x05, 0x07, 0x05, 0x01, 0x00, 0x00],
  );
  let nine: Vec<Option<u8>> = (0..8).map(Some).chain([None]).collect();
  list(nine, &[0x0c, 0x13, 0xff, 0x00, 0, 1, 2, 3, 4, 5, 6, 7, 0]);
  let eight: Vec<Option<u8>> = (0..7).map(Some).chain([None]).collect();
  list(eight, &[0x0a, 0x11, 0x7f, 0, 1, 2, 3, 4, 5, 6, 0]);
  list(
    vec![Some('A'), None, Some('\u{1d11e}')],
    &[0x07, 0x07, 0x05, 0x41, 0x00, 0x9e, 0xa2, 0x07],
  );
}

/// The same under the other encoding of an element, whose marker is named.
#[test]
fn lists_under_a_marker_by_name() {
  type Short = ListMarker<ScalarMarker<u32, Varint>>;
  let bytes = [0x04, 0x02, 0x01, 0xac, 0x02];
  assert_eq!(written::<Short, Vec<u32>>(&vec![1, 300]), bytes);
  assert_eq!(read::<Short, Vec<u32>>(&bytes), Ok(vec![1, 300]));
  let view = read::<Short, Numbers<'_, u32>>(&bytes).unwrap();
  assert_eq!(written::<Short, _>(&view), bytes);

  type Signed = ListMarker<NullMarker<ScalarMarker<i64, Varint>>>;
  let value = vec![Some(-1_i64), None, Some(1 << 62)];
  let bytes = [
    0x0e, 0x07, 0x05, 0x01, 0x00, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01,
  ];
  assert_eq!(written::<Signed, Vec<Option<i64>>>(&value), bytes);
  assert_eq!(read::<Signed, Vec<Option<i64>>>(&bytes), Ok(value.clone()));
  let view = read::<Signed, Numbers<'_, Option<i64>>>(&bytes).unwrap();
  assert_eq!(view.to_vec(), value);
  assert_eq!(written::<Signed, _>(&view), bytes);
  for end in 0..bytes.len() {
    assert!(read::<Signed, Vec<Option<i64>>>(&bytes[..end]).is_err());
  }

  let overlong = [0x03, 0x01, 0x80, 0x00];
  assert_eq!(read::<Short, Vec<u32>>(&overlong), Err((OverlongVarint, 2)));
  assert_eq!(
    read::<Short, Numbers<'_, u32>>(&overlong).err(),
    Some((OverlongVarint, 2))
  );
}

type Opaque16 = ScalarMarker<[u8; 16], Fixed128>;
type Opaque32 = ScalarMarker<[u8; 32], Fixed256>;

/// `0, 1, 2` and so on, `N` of them.
fn counting<const N: usize>() -> [u8; N] {
  core::array::from_fn(|i| i as u8)
}

#[test]
fn texts_bytes_and_opaque_values_at_their_limits() {
  same(String::new(), &[0x00]);
  same(String::from("é"), &[0x02, 0xc3, 0xa9]);
  same(Box::<str>::from("é"), &[0x02, 0xc3, 0xa9]);
  same(Rc::<str>::from("é"), &[0x02, 0xc3, 0xa9]);
  #[cfg(target_has_atomic = "ptr")]
  same(Arc::<str>::from("é"), &[0x02, 0xc3, 0xa9]);
  same(
    vec![Some(Box::<str>::from("")), None],
    &[0x04, 0x05, 0x01, 0x00, 0x00],
  );

  let bytes = vec![0xde_u8, 0xad];
  assert_eq!(written::<BytesMarker, Vec<u8>>(&bytes), [0x02, 0xde, 0xad]);
  assert_eq!(written::<BytesMarker, [u8]>(&bytes), [0x02, 0xde, 0xad]);
  assert_eq!(
    written_part::<BytesMarker, Vec<u8>>(&bytes),
    [0x02, 0xde, 0xad]
  );
  assert_eq!(read::<BytesMarker, Vec<u8>>(&[0x02, 0xde, 0xad]), Ok(bytes));

  let value = counting::<16>();
  assert_eq!(written::<Opaque16, [u8; 16]>(&value), value);
  assert_eq!(read::<Opaque16, [u8; 16]>(&value), Ok(value));
  let value = counting::<32>();
  assert_eq!(written::<Opaque32, [u8; 32]>(&value), value);
  assert_eq!(read::<Opaque32, [u8; 32]>(&value), Ok(value));
}

#[test]
fn texts_and_bytes_that_are_refused() {
  assert_eq!(refused::<String>(&[0x01, 0xff]), (InvalidUtf8, 1));
  assert_eq!(refused::<Box<str>>(&[0x01, 0xff]), (InvalidUtf8, 1));
  assert_eq!(refused::<String>(&[0x03, 0x61]), (UnexpectedEnd, 1));
  let long = [0x80, 0x80, 0x80, 0x80, 0x80];
  assert_eq!(
    read::<BytesMarker, Vec<u8>>(&long),
    Err((IntegerOverflow, 0))
  );
}

#[test]
fn the_handles_of_packvec() {
  same(Utf8Bytes::new(), &[0x00]);
  same(Utf8Bytes::copy_from_str("é"), &[0x02, 0xc3, 0xa9]);
  same(Utf8BytesN::<24>::new(), &[0x00]);
  same(Utf8BytesN::<24>::copy_from_str("é"), &[0x02, 0xc3, 0xa9]);
  same(Utf8BytesMut::new(), &[0x00]);
  same(Utf8BytesMut::copy_from_str("é"), &[0x02, 0xc3, 0xa9]);
  same(Bytes::copy_from_slice(&[0xde, 0xad]), &[0x02, 0xde, 0xad]);
  same(
    BytesMut::try_copy_from_slice(&[0xde, 0xad]).unwrap(),
    &[0x02, 0xde, 0xad],
  );
  same(
    vec![Some(Utf8Bytes::new()), None],
    &[0x04, 0x05, 0x01, 0x00, 0x00],
  );
  same(
    vec![Bytes::new(), Bytes::copy_from_slice(&[0])],
    &[0x04, 0x02, 0x00, 0x01, 0x00],
  );

  assert_eq!(refused::<Utf8Bytes>(&[0x01, 0xff]), (InvalidUtf8, 1));
  assert_eq!(refused::<Utf8Bytes>(&[0x03, 0x61]), (UnexpectedEnd, 1));
}

/// A handle of one word holds what stands in it, and no more.
#[test]
fn too_long_for_its_type() {
  type Text = Utf8Vec<Word>;
  type Octets = packvec::Vec<u8, Word>;
  let room = Text::INLINE_CAPACITY;
  assert_eq!(Octets::INLINE_CAPACITY, room);
  let too_long = DecodeErrorKind::Rejected(Rejected::new("longer than its type holds"));

  let fits = "a".repeat(room);
  let bytes = written::<StringMarker, str>(&fits);
  let text = read::<StringMarker, Text>(&bytes).unwrap();
  assert_eq!(text.as_str(), fits);
  let octets = read::<BytesMarker, Octets>(&bytes).unwrap();
  assert_eq!(octets.as_slice(), fits.as_bytes());

  let over = "a".repeat(room + 1);
  let bytes = written::<StringMarker, str>(&over);
  assert_eq!(
    read::<StringMarker, Text>(&bytes).err(),
    Some((too_long, 0))
  );
  assert_eq!(
    read::<BytesMarker, Octets>(&bytes).err(),
    Some((too_long, 0))
  );

  let context = Context::default();
  let cx = &mut DecodeCx::new(&context);
  let refused = Some(DecodeError::new(too_long, 0));
  let copy: Result<Text, _> = over.as_str().to_owned_shape(cx);
  assert_eq!(copy.err(), refused);
  let copy: Result<Octets, _> = over.as_bytes().to_owned_shape(cx);
  assert_eq!(copy.err(), refused);
}

/// The same three bytes, as bytes and as a list of numbers.
#[test]
fn a_label_decides() {
  let value = vec![1_u8, 2, 3];
  assert_eq!(written::<BytesMarker, Vec<u8>>(&value), [3, 1, 2, 3]);
  same::<Vec<u8>>(value, &[0x04, 0x03, 1, 2, 3]);
}

/// A `Cow` of bytes is a copy, so it can outlive what it was read from, and it is charged.
#[test]
fn a_cow_of_bytes_owns() {
  let read = {
    let input = written::<BytesMarker, [u8]>(&[7; 100]);
    assert_eq!(
      read_within::<BytesMarker, Cow<'static, [u8]>>(&input, 99),
      Err((DecodeErrorKind::MemoryLimit, 0))
    );
    read_within::<BytesMarker, Cow<'static, [u8]>>(&input, 100).unwrap()
  };
  assert!(matches!(&read, Cow::Owned(owned) if *owned == [7; 100]));
}

/// What a `&[u8]` points to stands in the input.
#[test]
fn what_the_input_lends_as_bytes() {
  let input = [0x02, 0xde, 0xad];
  let bytes = read::<BytesMarker, &[u8]>(&input).unwrap();
  assert_eq!(bytes.as_ptr(), &raw const input[1]);
}

#[test]
fn lists_of_texts_bytes_and_opaque_values() {
  list(
    vec![Some(String::new()), None, Some(String::from("hi"))],
    &[0x07, 0x07, 0x05, 0x00, 0x00, 0x02, b'h', b'i'],
  );

  type Strings = ListMarker<BytesMarker>;
  let value = vec![vec![], vec![0_u8]];
  let bytes = [0x04, 0x02, 0x00, 0x01, 0x00];
  assert_eq!(written::<Strings, Vec<Vec<u8>>>(&value), bytes);
  assert_eq!(read::<Strings, Vec<Vec<u8>>>(&bytes), Ok(value));
  assert_eq!(
    read::<Strings, Vec<&[u8]>>(&bytes),
    Ok(vec![&[][..], &[0][..]])
  );
  for end in 0..bytes.len() {
    assert!(read::<Strings, Vec<&[u8]>>(&bytes[..end]).is_err());
  }

  type Sixteen = ListMarker<NullMarker<Opaque16>>;
  let value = vec![None, Some(counting::<16>())];
  let mut bytes = vec![0x22, 0x05, 0x02];
  bytes.extend_from_slice(&[0; 16]);
  bytes.extend_from_slice(&counting::<16>());
  assert_eq!(written::<Sixteen, Vec<Option<[u8; 16]>>>(&value), bytes);
  assert_eq!(
    read::<Sixteen, Vec<Option<[u8; 16]>>>(&bytes),
    Ok(value.clone())
  );
  let view = read_within::<Sixteen, Numbers<'_, Option<[u8; 16]>>>(&bytes, 0).unwrap();
  assert_eq!(view.to_vec(), value);
  assert_eq!(written::<Sixteen, _>(&view), bytes);
  for end in 0..bytes.len() {
    assert!(read::<Sixteen, Vec<Option<[u8; 16]>>>(&bytes[..end]).is_err());
  }
}

/// A closed enum with numbers of 32 bits.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Color {
  Red,
  Green,
  Blue,
  Black,
  Far,
}

impl Enum for Color {
  type Repr = u32;
  const NAME: &'static str = "Color";

  fn number(self) -> u32 {
    match self {
      Self::Red => 0,
      Self::Green => 1,
      Self::Blue => 2,
      Self::Black => 3,
      Self::Far => 300,
    }
  }

  fn from_number(number: u32) -> Option<Self> {
    [Self::Red, Self::Green, Self::Blue, Self::Black, Self::Far]
      .into_iter()
      .find(|value| value.number() == number)
  }
}
crate::enum_leaf!(Color: Groto);

/// A closed enum with numbers that have a sign.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Level {
  Least,
  Low,
  Middle,
  High,
  Most,
}

impl Enum for Level {
  type Repr = i8;
  const NAME: &'static str = "Level";

  fn number(self) -> i8 {
    match self {
      Self::Least => -128,
      Self::Low => -1,
      Self::Middle => 0,
      Self::High => 1,
      Self::Most => 127,
    }
  }

  fn from_number(number: i8) -> Option<Self> {
    [Self::Least, Self::Low, Self::Middle, Self::High, Self::Most]
      .into_iter()
      .find(|value| value.number() == number)
  }
}
crate::enum_leaf!(Level: Groto);

/// Three open enums, which differ in the type of their numbers.
macro_rules! open_enum {
  ($name:ident: $repr:ty) => {
    #[derive(Debug, Clone, Copy, PartialEq)]
    #[non_exhaustive]
    enum $name {
      A,
      B,
      Unknown($repr),
    }

    impl Enum for $name {
      type Repr = $repr;
      const NAME: &'static str = stringify!($name);

      fn number(self) -> $repr {
        match self {
          Self::A => 0,
          Self::B => 1,
          Self::Unknown(number) => number,
        }
      }

      fn from_number(number: $repr) -> Option<Self> {
        Some(match number {
          0 => Self::A,
          1 => Self::B,
          other => Self::Unknown(other),
        })
      }
    }
    crate::enum_leaf!($name: Groto);
  };
}
open_enum!(Code: u32);
open_enum!(Shade: i8);
open_enum!(Tone: u8);

#[test]
fn each_enum_at_its_limits() {
  limits(Color::Red, &[0x00], &[0x00]);
  limits(Color::Far, &[0xac, 0x02], &[0xac, 0x02]);
  let largest = [0xff, 0xff, 0xff, 0xff, 0x0f];
  limits(Code::Unknown(u32::MAX), &largest, &largest);
  limits(Level::Low, &[0x01], &[0x01]);
  limits(Level::Least, &[0xff, 0x01], &[0xff, 0x01]);
  limits(Level::Most, &[0xfe, 0x01], &[0xfe, 0x01]);
  limits(Tone::Unknown(u8::MAX), &[0xff, 0x01], &[0xff, 0x01]);
  limits(Shade::Unknown(-2), &[0x03], &[0x03]);
}

/// The type of the numbers is asked first, and then the enum.
#[test]
fn enums_that_are_refused() {
  assert_eq!(refused::<Color>(&[0x04]), (UnknownEnumValue, 0));
  assert_eq!(
    refused::<Code>(&[0x80, 0x80, 0x80, 0x80, 0x10]),
    (IntegerOverflow, 0)
  );
  assert_eq!(refused::<Level>(&[0x04]), (UnknownEnumValue, 0));
  assert_eq!(refused::<Level>(&[0x80, 0x02]), (IntegerOverflow, 0));
  assert_eq!(refused::<Tone>(&[0x80, 0x02]), (IntegerOverflow, 0));
  assert_eq!(
    refused::<Vec<Color>>(&[0x02, 0x01, 0x04]),
    (UnknownEnumValue, 2)
  );
}

/// `02` is one value where the numbers have a sign, and another where they have none.
#[test]
fn the_same_byte() {
  assert_eq!(read::<Single<Level>, Level>(&[0x02]), Ok(Level::High));
  assert_eq!(read::<Single<Color>, Color>(&[0x02]), Ok(Color::Blue));
}

/// Each element is a varint, whatever the width of the numbers.
#[test]
fn lists_of_enums() {
  list(
    vec![Color::Red, Color::Far],
    &[0x04, 0x02, 0x00, 0xac, 0x02],
  );
  list(
    vec![Level::Low, Level::Most],
    &[0x04, 0x02, 0x01, 0xfe, 0x01],
  );
  list(
    vec![Some(Level::Low), None],
    &[0x04, 0x05, 0x01, 0x01, 0x00],
  );
}

#[test]
fn a_bool_in_a_list_is_0_or_1() {
  assert_eq!(
    refused::<Vec<bool>>(&[0x03, 0x02, 0x01, 0x02]),
    (InvalidBool, 3)
  );
}

#[cfg(target_has_atomic = "ptr")]
#[test]
fn packvec_lists_under_list_marker() {
  use crate::{
    codec::{EachRef, PartialDecode, Whole},
    context::{Common, DuplicateFieldPolicy},
    groto::{
      field::{At, list_form, read_fields},
      stream::{StreamIds, list_len, write_list},
    },
    limits::{Budget, Limits},
    selector::Selector,
    shape::{Complete, Keep},
    testing::both_ways,
  };
  use packvec::DefaultSize;

  type FixedU32 = ListMarker<ScalarMarker<u32, Fixed32>>;
  type VarU32 = ListMarker<ScalarMarker<u32, Varint>>;
  type FixedU8 = ListMarker<ScalarMarker<u8, Fixed8>>;
  type NullU32 = ListMarker<NullMarker<ScalarMarker<u32, Fixed32>>>;
  type Texts = ListMarker<StringMarker>;

  // Empty and non-empty lists of numbers match `Vec<u32>` byte-for-byte.
  let empty_bytes = written::<FixedU32, Vec<u32>>(&vec![]);
  let empty_pv: packvec::Vec<u32, DefaultSize> = read::<FixedU32, _>(&empty_bytes).unwrap();
  assert!(empty_pv.is_empty());
  assert_eq!(written::<FixedU32, _>(&empty_pv), empty_bytes);

  let nums = vec![1_u32, 300, 7];
  let fixed_bytes = written::<FixedU32, _>(&nums);
  let pv: packvec::Vec<u32, DefaultSize> = read::<FixedU32, _>(&fixed_bytes).unwrap();
  assert_eq!(pv.as_slice(), nums.as_slice());
  assert_eq!(written::<FixedU32, _>(&pv), fixed_bytes);
  assert_eq!(written_part::<FixedU32, _>(&pv), fixed_bytes);

  let var_bytes = written::<VarU32, _>(&nums);
  let pv_var: packvec::Vec<u32, DefaultSize> = read::<VarU32, _>(&var_bytes).unwrap();
  assert_eq!(pv_var.as_slice(), nums.as_slice());
  assert_eq!(written::<VarU32, _>(&pv_var), var_bytes);

  // `packvec::Vec<u8, S>` is bytes by default and a list of numbers under `list(..)`.
  let octets: packvec::Vec<u8, DefaultSize> =
    packvec::Vec::try_copy_from_slice(&[1, 2, 3]).unwrap();
  assert_eq!(written::<BytesMarker, _>(&octets), [3, 1, 2, 3]);
  assert_eq!(written::<FixedU8, _>(&octets), [4, 3, 1, 2, 3]);
  let octets_list: packvec::Vec<u8, DefaultSize> = read::<FixedU8, _>(&[4, 3, 1, 2, 3]).unwrap();
  assert_eq!(octets_list.as_slice(), [1, 2, 3]);

  // Nullable leaf elements and non-`Copy` leaf elements (`Utf8Bytes`).
  let null_nums = vec![Some(1_u32), None, Some(300)];
  let null_bytes = written::<NullU32, _>(&null_nums);
  let mut pv_null: packvec::Vec<Option<u32>, DefaultSize> =
    read::<NullU32, _>(&null_bytes).unwrap();
  assert_eq!(pv_null.as_slice(), null_nums.as_slice());
  pv_null.keep(&()).unwrap();
  let mut budget = Budget::new(Limits::DEFAULT.with_element_memory(0));
  let part = Complete::into_partial(pv_null, &mut budget).unwrap();
  let whole =
    <packvec::Vec<Option<u32>, DefaultSize> as Complete>::complete(part, &mut budget).unwrap();
  assert_eq!(whole.as_slice(), null_nums.as_slice());

  let texts_vec = vec![
    Utf8Bytes::copy_from_str("hello"),
    Utf8Bytes::copy_from_str("a text longer than thirty bytes to allocate"),
  ];
  let texts_bytes = written::<Texts, _>(&texts_vec);
  let pv_texts: packvec::Vec<Utf8Bytes, DefaultSize> = read::<Texts, _>(&texts_bytes).unwrap();
  assert_eq!(pv_texts.as_slice(), texts_vec.as_slice());
  assert_eq!(written::<Texts, _>(&pv_texts), texts_bytes);

  // `merge` and `partial_merge` append records without losing earlier elements; a shared clone
  // cannot be unwrapped in place and is refused instead of panicking.
  let context = Context::default();
  let merged = {
    let cx = &mut DecodeCx::new(&context);
    let first = <packvec::Vec<u32, DefaultSize> as Decode<'_, Groto, FixedU32>>::decode(
      &mut Reader::new(&fixed_bytes),
      cx,
    )
    .unwrap();
    <packvec::Vec<u32, DefaultSize> as Decode<'_, Groto, FixedU32>>::merge(
      first,
      &mut Reader::new(&fixed_bytes),
      cx,
    )
    .unwrap()
  };
  assert_eq!(merged.as_slice(), [1, 300, 7, 1, 300, 7]);
  let shared_err = {
    let cx = &mut DecodeCx::new(&context);
    <packvec::Vec<u32, DefaultSize> as Decode<'_, Groto, FixedU32>>::merge(
      pv.clone(),
      &mut Reader::new(&fixed_bytes),
      cx,
    )
    .unwrap_err()
  };
  assert_eq!(
    (shared_err.kind(), shared_err.offset()),
    (
      DecodeErrorKind::Rejected(Rejected::new("shared handle cannot be merged")),
      0
    )
  );
  let all = <FixedU32 as crate::marker::Marker>::Selector::ALL;
  let partial_merged = {
    let cx = &mut DecodeCx::new(&context);
    let first =
      <packvec::Vec<u32, DefaultSize> as PartialDecode<'_, Groto, FixedU32>>::partial_decode(
        &mut Reader::new(&fixed_bytes),
        &all,
        cx,
      )
      .unwrap();
    <packvec::Vec<u32, DefaultSize> as PartialDecode<'_, Groto, FixedU32>>::partial_merge(
      first,
      &mut Reader::new(&fixed_bytes),
      &all,
      cx,
    )
    .unwrap()
  };
  assert_eq!(partial_merged.as_slice(), [1, 300, 7, 1, 300, 7]);

  // `EachRef` and `Grow` round-trip through streamed records and `ProtobufMerge` join.
  let mut seen = Vec::new();
  pv.each(|&x| {
    seen.push(x);
    Ok::<(), ()>(())
  })
  .unwrap();
  assert_eq!(seen, nums);

  let ids = StreamIds::list::<Single<u32>>(3);
  let streamed = both_ways(
    |cx| list_len::<Single<u32>, u32, _, _>(&ids, &pv, &Whole, cx),
    |out, cx| write_list::<Single<u32>, u32, _, _>(&ids, &pv, &Whole, out, cx),
  );
  let merging = Context::default()
    .with_common(Common::default().with_duplicates(DuplicateFieldPolicy::ProtobufMerge));
  let twice = [streamed.as_slice(), streamed.as_slice()].concat();
  let mut slot: Option<packvec::Vec<u32, DefaultSize>> = None;
  read_fields::<1, _, _>(
    &mut Reader::new(&twice),
    &mut DecodeCx::new(&merging),
    |key| {
      list_form::<Single<u32>>(key)
        .filter(|_| key.tag() == 3)
        .map(|form| (At::<0>, form))
    },
    |_, mut record| {
      record.container(
        &ids,
        &mut slot,
        <packvec::Vec<u32, DefaultSize> as Decode<'_, Groto, FixedU32>>::decode,
        <u32 as Decode<'_, Groto, Single<u32>>>::decode,
        <u32 as Decode<'_, Groto, Single<u32>>>::null,
      )
    },
  )
  .unwrap();
  assert_eq!(slot.unwrap().as_slice(), [1, 300, 7, 1, 300, 7]);

  // Concrete `IntoOwnedShape` from both `Numbers<'_, E>` and `Vec<R>`.
  let cx = &mut DecodeCx::new(&context);
  let view = Numbers::from_slice(&nums);
  let from_numbers: packvec::Vec<u32, DefaultSize> = view.to_owned_shape(cx).unwrap();
  assert_eq!(from_numbers.as_slice(), nums.as_slice());
  let lent_texts = vec!["hello", "a text longer than thirty bytes to allocate"];
  let from_vec: packvec::Vec<Utf8Bytes, DefaultSize> = lent_texts.to_owned_shape(cx).unwrap();
  assert_eq!(from_vec.as_slice(), texts_vec.as_slice());

  // A one-word handle accepts an empty list and rejects a non-empty shared list.
  let empty_word: packvec::Vec<u32, Word> = read::<FixedU32, _>(&empty_bytes).unwrap();
  assert!(empty_word.is_empty());
  let too_long = DecodeErrorKind::Rejected(Rejected::new("longer than its type holds"));
  assert_eq!(
    read::<FixedU32, packvec::Vec<u32, Word>>(&fixed_bytes).err(),
    Some((too_long, 0))
  );
}

#[cfg(feature = "bytes_1")]
#[test]
fn bytes_crate_as_bytes_and_list() {
  use bytes_1::Bytes as ByteBuf;

  use crate::{
    codec::{EachRef, PartialDecode, Whole},
    context::{Common, DuplicateFieldPolicy},
    groto::{
      field::{At, list_form, read_fields},
      stream::{StreamIds, list_len, write_list},
    },
    testing::both_ways,
  };

  type FixedU8 = ListMarker<ScalarMarker<u8, Fixed8>>;

  same(ByteBuf::new(), &[0x00]);
  same(ByteBuf::from_static(&[0xde, 0xad]), &[0x02, 0xde, 0xad]);
  same(
    vec![Some(ByteBuf::new()), None, Some(ByteBuf::from_static(&[7]))],
    &[0x06, 0x07, 0x05, 0x00, 0x00, 0x01, 0x07],
  );

  // `BytesMarker` respects the element memory limit.
  let long = written::<BytesMarker, [u8]>(&[7; 100]);
  assert_eq!(
    read_within::<BytesMarker, ByteBuf>(&long, 99),
    Err((DecodeErrorKind::MemoryLimit, 0))
  );
  assert_eq!(
    read_within::<BytesMarker, ByteBuf>(&long, 100)
      .unwrap()
      .as_ref(),
    [7; 100].as_slice()
  );

  // Under `list(..)`, `bytes::Bytes` is a list of `u8`.
  let sample = ByteBuf::from_static(&[1, 2, 3]);
  let list_bytes = [0x04, 0x03, 1, 2, 3];
  assert_eq!(written::<FixedU8, _>(&sample), list_bytes);
  assert_eq!(written_part::<FixedU8, _>(&sample), list_bytes);
  let decoded: ByteBuf = read::<FixedU8, _>(&list_bytes).unwrap();
  assert_eq!(decoded, sample);

  let context = Context::default();
  let cx = &mut DecodeCx::new(&context);
  // Merging onto a static `Bytes` does not abort or rely on uniqueness.
  let merged = <ByteBuf as Decode<'_, Groto, FixedU8>>::merge(
    sample.clone(),
    &mut Reader::new(&list_bytes),
    cx,
  )
  .unwrap();
  assert_eq!(merged.as_ref(), [1, 2, 3, 1, 2, 3].as_slice());
  let partial = <ByteBuf as PartialDecode<'_, Groto, FixedU8>>::partial_decode(
    &mut Reader::new(&list_bytes),
    &(),
    cx,
  )
  .unwrap();
  let partial = <ByteBuf as PartialDecode<'_, Groto, FixedU8>>::partial_merge(
    partial,
    &mut Reader::new(&list_bytes),
    &(),
    cx,
  )
  .unwrap();
  assert_eq!(partial.as_ref(), [1, 2, 3, 1, 2, 3].as_slice());

  // `EachRef` and `Grow` through streamed records.
  let mut seen = Vec::new();
  sample
    .each(|&b| {
      seen.push(b);
      Ok::<(), ()>(())
    })
    .unwrap();
  assert_eq!(seen, [1, 2, 3]);
  let ids = StreamIds::list::<Single<u8>>(3);
  let streamed = both_ways(
    |cx| list_len::<Single<u8>, u8, _, _>(&ids, &sample, &Whole, cx),
    |out, cx| write_list::<Single<u8>, u8, _, _>(&ids, &sample, &Whole, out, cx),
  );
  let merging = Context::default()
    .with_common(Common::default().with_duplicates(DuplicateFieldPolicy::ProtobufMerge));
  let twice = [streamed.as_slice(), streamed.as_slice()].concat();
  let mut slot: Option<ByteBuf> = None;
  read_fields::<1, _, _>(
    &mut Reader::new(&twice),
    &mut DecodeCx::new(&merging),
    |key| {
      list_form::<Single<u8>>(key)
        .filter(|_| key.tag() == 3)
        .map(|form| (At::<0>, form))
    },
    |_, mut record| {
      record.container(
        &ids,
        &mut slot,
        <ByteBuf as Decode<'_, Groto, FixedU8>>::decode,
        <u8 as Decode<'_, Groto, Single<u8>>>::decode,
        <u8 as Decode<'_, Groto, Single<u8>>>::null,
      )
    },
  )
  .unwrap();
  assert_eq!(slot.unwrap().as_ref(), [1, 2, 3, 1, 2, 3].as_slice());

  // `IntoOwnedShape` from `&[u8]`, `Vec<u8>`, and `Numbers<'_, u8>`.
  let from_slice: ByteBuf = (&[1_u8, 2, 3][..]).to_owned_shape(cx).unwrap();
  let from_vec: ByteBuf = vec![1_u8, 2, 3].to_owned_shape(cx).unwrap();
  let from_numbers: ByteBuf = Numbers::from_slice(&[1_u8, 2, 3])
    .to_owned_shape(cx)
    .unwrap();
  assert_eq!(from_slice, sample);
  assert_eq!(from_vec, sample);
  assert_eq!(from_numbers, sample);
}

#[cfg(feature = "cower_0_1")]
#[test]
fn cower_texts_and_bytes() {
  use cower_0_1::{
    BorrowedPolicy, Cow as CowerCow, CowRepr, StaticPolicy, ToOwned as CowerToOwned,
  };

  // Default policy (`String` / `Vec<u8>`) over `Global`.
  same(CowerCow::<str>::borrowed(""), &[0x00]);
  same(CowerCow::<str>::borrowed("é"), &[0x02, 0xc3, 0xa9]);
  same(
    CowerCow::<str>::owned(String::from("é")),
    &[0x02, 0xc3, 0xa9],
  );
  let read_text = {
    let input = written::<StringMarker, str>(&"a".repeat(100));
    assert_eq!(
      read_within::<StringMarker, CowerCow<'static, str>>(&input, 99),
      Err((DecodeErrorKind::MemoryLimit, 0))
    );
    read_within::<StringMarker, CowerCow<'static, str>>(&input, 100).unwrap()
  };
  assert!(read_text.is_owned() && read_text.as_ref() == "a".repeat(100).as_str());

  let octets = [0x02, 0xde, 0xad];
  let borrowed_bytes: CowerCow<'_, [u8]> = CowerCow::borrowed(&[0xde, 0xad]);
  assert_eq!(written::<BytesMarker, _>(&borrowed_bytes), octets);
  assert_eq!(written_part::<BytesMarker, _>(&borrowed_bytes), octets);
  let read_bytes = {
    let input = written::<BytesMarker, [u8]>(&[7; 100]);
    assert_eq!(
      read_within::<BytesMarker, CowerCow<'static, [u8]>>(&input, 99),
      Err((DecodeErrorKind::MemoryLimit, 0))
    );
    read_within::<BytesMarker, CowerCow<'static, [u8]>>(&input, 100).unwrap()
  };
  assert!(read_bytes.is_owned() && read_bytes.as_ref() == [7; 100].as_slice());

  // Custom policy backed by `packvec` handles over `Global`.
  enum PackedPolicy {}
  impl CowerToOwned<PackedPolicy> for str {
    type Owned = Utf8Bytes;
    type Storage<'a> = CowRepr<'a, Self, PackedPolicy>;
  }
  impl CowerToOwned<PackedPolicy> for [u8] {
    type Owned = Bytes;
    type Storage<'a> = CowRepr<'a, Self, PackedPolicy>;
  }
  same(
    CowerCow::<str, PackedPolicy>::borrowed("é"),
    &[0x02, 0xc3, 0xa9],
  );
  let packed_bytes: CowerCow<'static, [u8], PackedPolicy> =
    read::<BytesMarker, _>(&octets).unwrap();
  assert!(packed_bytes.is_owned() && packed_bytes.as_ref() == [0xde, 0xad].as_slice());
  let context = Context::default();
  let copied: CowerCow<'static, [u8], PackedPolicy> = (&[0xde_u8, 0xad][..])
    .to_owned_shape(&mut DecodeCx::new(&context))
    .unwrap();
  assert!(copied.is_owned() && copied.as_ref() == [0xde, 0xad].as_slice());

  // Read-only policies still encode.
  let static_text: CowerCow<'_, str, StaticPolicy> = CowerCow::borrowed("hi");
  assert_eq!(written::<StringMarker, _>(&static_text), [2, b'h', b'i']);
  let borrowed_only: CowerCow<'_, [u8], BorrowedPolicy> = CowerCow::borrowed(b"hi");
  assert_eq!(written::<BytesMarker, _>(&borrowed_only), [2, b'h', b'i']);
}

#[cfg(feature = "half_2")]
#[test]
fn half_floats() {
  use half_2::f16;

  use crate::groto::encoding::{Fixed16, Varint};

  // Singular encoding: varint of the 16 IEEE 754 bits.
  same(f16::from_f32(0.0), &[0x00]);
  same(f16::from_f32(-0.0), &[0x80, 0x80, 0x02]);
  same(f16::from_f32(1.5), &[0x80, 0x7c]);
  same(f16::from_f32(-1.0), &[0x80, 0xf8, 0x02]);

  // All 16-bit NaN payloads survive round-trip verbatim.
  let nan = f16::from_bits(0xffff);
  assert_eq!(
    written::<ScalarMarker<f16, Varint>, _>(&nan),
    [0xff, 0xff, 0x03]
  );
  let decoded = read::<ScalarMarker<f16, Varint>, f16>(&[0xff, 0xff, 0x03]).unwrap();
  assert_eq!(decoded.to_bits(), 0xffff);
  assert_eq!(written::<ScalarMarker<f16, Fixed16>, _>(&nan), [0xff, 0xff]);
  let decoded_packed = read::<ScalarMarker<f16, Fixed16>, f16>(&[0xff, 0xff]).unwrap();
  assert_eq!(decoded_packed.to_bits(), 0xffff);

  // Values above 65,535 are refused as integer overflow.
  assert_eq!(
    read::<ScalarMarker<f16, Varint>, f16>(&[0x80, 0x80, 0x04]),
    Err((DecodeErrorKind::IntegerOverflow, 0))
  );

  // Packed lists hold 2-byte little-endian elements; nullable lists hold zero null slots.
  same(
    vec![f16::from_f32(1.5), f16::from_f32(-1.0)],
    &[0x05, 0x02, 0x00, 0x3e, 0x00, 0xbc],
  );
  same(
    vec![Some(f16::from_f32(1.5)), None],
    &[0x06, 0x05, 0x01, 0x00, 0x3e, 0x00, 0x00],
  );

  // Borrowed number view reads without copying and exposes exact elements.
  let packed = [0x05, 0x02, 0x00, 0x3e, 0x00, 0xbc];
  let view = borrow::<Vec<f16>>(&packed, 0).unwrap();
  assert_eq!(view.len(), 2);
  assert_eq!(view.get(0).map(f16::to_bits), Some(0x3e00));
  assert_eq!(view.get(1).map(f16::to_bits), Some(0xbc00));
}

#[cfg(feature = "uuid_1")]
#[test]
fn uuids() {
  use std::collections::{BTreeMap, BTreeSet};

  use uuid_1::Uuid;

  use crate::groto::{encoding::Fixed128, field::Head};

  const RAW: [u8; 16] = [
    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
  ];
  let uuid = Uuid::from_bytes(RAW);

  // Exact byte order, never byte-swapped.
  same(uuid, &RAW);
  assert_eq!(
    Head::field::<ScalarMarker<Uuid, Fixed128>>(9).as_bytes(),
    &[0x4c]
  );

  let mut packed_list = vec![0x11, 0x01];
  packed_list.extend_from_slice(&RAW);
  same(vec![uuid], &packed_list);

  // UUID is a valid map key and set member.
  same(BTreeSet::from([uuid]), &packed_list);
  let mut packed_map = vec![0x15, 0x01];
  packed_map.extend_from_slice(&RAW);
  packed_map.extend_from_slice(&7_u32.to_le_bytes());
  same(BTreeMap::from([(uuid, 7_u32)]), &packed_map);

  // Truncated input is refused.
  assert_eq!(
    read::<ScalarMarker<Uuid, Fixed128>, Uuid>(&RAW[..15]),
    Err((DecodeErrorKind::UnexpectedEnd, 0))
  );
}
