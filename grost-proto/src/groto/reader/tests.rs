use DecodeErrorKind::{
  IntegerOverflow, InvalidExtension, InvalidTag, OverlongVarint, UnexpectedEnd,
};

use super::*;
use crate::groto::{MAX_TAG, identifier};

type Number = Result<u64, DecodeErrorKind>;
type Refusal = (DecodeErrorKind, usize);

/// The width in bits, the bytes, and what comes of them. Each refusal is at byte 0.
const VARINTS: &[(u32, &[u8], Number)] = &[
  (32, &[0x00], Ok(0)),
  (32, &[0x7f], Ok(127)),
  (32, &[0x80, 0x01], Ok(128)),
  (32, &[0xac, 0x02], Ok(300)),
  (32, &[0xff, 0xff, 0xff, 0xff, 0x0f], Ok(4_294_967_295)),
  (
    64,
    &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01],
    Ok(18_446_744_073_709_551_615),
  ),
  (32, &[0x80, 0x00], Err(OverlongVarint)),
  (64, &[0xff, 0x80, 0x00], Err(OverlongVarint)),
  (32, &[0x80, 0x80, 0x80, 0x80, 0x00], Err(OverlongVarint)),
  (
    64,
    &[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00],
    Err(OverlongVarint),
  ),
  (32, &[0xff, 0xff, 0xff, 0xff, 0x10], Err(IntegerOverflow)),
  (32, &[0x80, 0x80, 0x80, 0x80, 0x80], Err(IntegerOverflow)),
  (
    64,
    &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
    Err(IntegerOverflow),
  ),
  (
    32,
    &[0x80, 0x80, 0x80, 0x80, 0x80, 0x00],
    Err(IntegerOverflow),
  ),
  (
    64,
    &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02],
    Err(IntegerOverflow),
  ),
  (
    64,
    &[
      0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
    ],
    Err(IntegerOverflow),
  ),
  (32, &[], Err(UnexpectedEnd)),
  (32, &[0x80], Err(UnexpectedEnd)),
  (32, &[0xff, 0xff, 0xff, 0xff], Err(UnexpectedEnd)),
];

/// Records that the reader does not know. `None` if it skips them all, or else the refusal and
/// where it stands.
const RECORDS: &[(&[u8], Option<Refusal>)] = &[
  (&[0x48, 0x01], None),
  (
    &[
      0x48, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
    ],
    None,
  ),
  (
    &[0x49, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07],
    None,
  ),
  (&[0x4a, 0x00], None),
  (&[0x4a, 0x01, 0x75], None),
  (&[0x4b, 0x01, 0x00], None),
  (&[0x4b, 0x01, 0x01], None),
  (
    &[
      0x4c, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
      0x0e, 0x0f,
    ],
    None,
  ),
  (&[0x4d, 0x00, 0x01, 0x02, 0x03], None),
  (
    &[
      0x4e, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
      0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c,
      0x1d, 0x1e, 0x1f,
    ],
    None,
  ),
  (&[0x4f, 0x01, 0x00], None),
  (&[0x4f, 0x02, 0x00], None),
  (&[0x4f, 0x03, 0x02, 0xaa, 0xbb], None),
  (&[0xff, 0xff, 0xff, 0xff, 0x0f, 0x03, 0x00], None),
  (&[0x4f, 0xff, 0xff, 0xff, 0xff, 0x0f, 0x00], None),
  (&[0x48, 0x80, 0x00], Some((OverlongVarint, 1))),
  (
    &[
      0x48, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x03,
    ],
    Some((IntegerOverflow, 1)),
  ),
  (
    &[
      0x48, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
    ],
    Some((IntegerOverflow, 1)),
  ),
  (&[0x48], Some((UnexpectedEnd, 1))),
  (&[0x49, 0x00, 0x01, 0x02], Some((UnexpectedEnd, 1))),
  (&[0x4a, 0x02, 0x75], Some((UnexpectedEnd, 2))),
  (&[0x4b, 0x03, 0x00], Some((UnexpectedEnd, 2))),
  (
    &[0x4a, 0xff, 0xff, 0xff, 0xff, 0x10],
    Some((IntegerOverflow, 1)),
  ),
  (&[0x4c, 0x00], Some((UnexpectedEnd, 1))),
  (&[0x4d, 0x00], Some((UnexpectedEnd, 1))),
  (&[0x4e, 0x00], Some((UnexpectedEnd, 1))),
  (&[0x4f, 0x00, 0x00], Some((InvalidExtension, 1))),
  (&[0x4f, 0x01, 0x01, 0x00], Some((InvalidExtension, 2))),
  (&[0x4f, 0x02, 0x01, 0x00], Some((InvalidExtension, 2))),
  (&[0x4f, 0x01, 0x05], Some((InvalidExtension, 2))),
  (&[0x4f, 0x01, 0x80, 0x00], Some((OverlongVarint, 2))),
  (&[0x4f, 0x03, 0x03, 0xaa, 0xbb], Some((UnexpectedEnd, 3))),
  (&[0x4f, 0x01], Some((UnexpectedEnd, 2))),
  (&[0x4f], Some((UnexpectedEnd, 1))),
  (&[0x4f, 0x03], Some((UnexpectedEnd, 2))),
  (&[0x02, 0x00], Some((InvalidTag, 0))),
  (&[0x07, 0x01, 0x00], Some((InvalidTag, 0))),
  (
    &[0x80, 0x80, 0x80, 0x80, 0x10, 0x00],
    Some((IntegerOverflow, 0)),
  ),
  (&[0x80], Some((UnexpectedEnd, 0))),
  (&[0x08, 0x01, 0x02, 0x00], Some((InvalidTag, 2))),
];

/// Reads a varint of `width` bits.
fn varint(reader: &mut Reader<'_>, width: u32) -> Result<u64, DecodeError> {
  match width {
    32 => reader.varint32().map(u64::from),
    _ => reader.varint64(),
  }
}

/// Skips every record.
fn walk(reader: &mut Reader<'_>) -> Result<(), DecodeError> {
  while let Some(key) = reader.key()? {
    reader.skip(key)?;
  }
  Ok(())
}

#[test]
fn varints() {
  for &(width, bytes, expected) in VARINTS {
    let mut reader = Reader::new(bytes);
    let expected = expected.map_err(|kind| DecodeError::new(kind, 0));
    assert_eq!(
      varint(&mut reader, width),
      expected,
      "{width} bits, {bytes:02x?}"
    );
    if expected.is_ok() {
      assert!(reader.is_empty(), "{bytes:02x?}");
    }
  }
}

#[test]
fn a_varint_ends_where_its_last_byte_does() {
  for &(width, bytes, expected) in VARINTS {
    let Ok(expected) = expected else { continue };
    let mut input = [0xff; 16];
    input[..bytes.len()].copy_from_slice(bytes);
    let mut reader = Reader::new(&input);
    assert_eq!(varint(&mut reader, width), Ok(expected), "{bytes:02x?}");
    assert_eq!(reader.offset(), bytes.len(), "{bytes:02x?}");
  }
}

#[test]
fn unknown_records() {
  for &(bytes, refusal) in RECORDS {
    let mut reader = Reader::new(bytes);
    let expected = match refusal {
      None => Ok(()),
      Some((kind, offset)) => Err(DecodeError::new(kind, offset)),
    };
    assert_eq!(walk(&mut reader), expected, "{bytes:02x?}");
    if expected.is_ok() {
      assert!(reader.is_empty(), "{bytes:02x?}");
    }
  }
}

#[test]
fn every_prefix_ends() {
  for &(bytes, refusal) in RECORDS {
    if refusal.is_some() {
      continue;
    }
    assert_eq!(Reader::new(&bytes[..0]).key(), Ok(None));
    for cut in 1..bytes.len() {
      let mut reader = Reader::new(&bytes[..cut]);
      let error = walk(&mut reader).unwrap_err();
      assert_eq!(error.kind(), UnexpectedEnd, "{:02x?}", &bytes[..cut]);
      assert_eq!(reader.offset(), error.offset(), "{:02x?}", &bytes[..cut]);
    }
  }
}

#[test]
fn the_reader_stands_where_the_error_says() {
  for &(width, bytes, _) in VARINTS {
    let mut reader = Reader::new(bytes);
    if let Err(error) = varint(&mut reader, width) {
      assert_eq!(reader.offset(), error.offset(), "{bytes:02x?}");
    }
  }
  for &(bytes, _) in RECORDS {
    let mut reader = Reader::new(bytes);
    if let Err(error) = walk(&mut reader) {
      assert_eq!(reader.offset(), error.offset(), "{bytes:02x?}");
    }
  }
}

#[test]
fn bytes_of_a_known_number() {
  let mut reader = Reader::new(&[1, 2, 3, 4, 5]);
  assert_eq!(reader.take(0), Ok(&b""[..]));
  assert_eq!(reader.take(2), Ok(&[1, 2][..]));
  assert_eq!(reader.array::<1>(), Ok([3]));
  assert_eq!(reader.rest(), [4, 5]);

  let error = DecodeError::new(UnexpectedEnd, 3);
  assert_eq!(reader.take(3), Err(error));
  assert_eq!(reader.take(usize::MAX), Err(error));
  assert_eq!(reader.array::<3>(), Err(error));
  assert_eq!(reader.offset(), 3);

  assert_eq!(reader.array::<2>(), Ok([4, 5]));
  assert_eq!(reader.array::<0>(), Ok([]));
  assert!(reader.is_empty());
}

/// The largest length. On a 32-bit target it is `usize::MAX` too.
#[test]
fn the_largest_length() {
  let bytes = [0x4a, 0xff, 0xff, 0xff, 0xff, 0x0f, 0x00];
  let mut reader = Reader::new(&bytes);
  assert_eq!(walk(&mut reader), Err(DecodeError::new(UnexpectedEnd, 6)));
  assert_eq!(reader.offset(), 6);
}

#[test]
fn keys() {
  let mut reader = Reader::new(&[0x48, 0x01, 0x4f, 0x80, 0x01, 0x00]);
  let key = reader.key().unwrap().unwrap();
  assert_eq!((key.identifier(), key.tag()), (0x48, 9));
  assert_eq!((key.wire_type(), key.code()), (WireType::Varint, 0));
  reader.skip(key).unwrap();
  let key = reader.key().unwrap().unwrap();
  assert_eq!((key.identifier(), key.tag()), (0x4f, 9));
  assert_eq!((key.wire_type(), key.code()), (WireType::Extended, 128));
  assert_eq!(reader.offset(), 5);
}

#[test]
fn an_identifier_is_a_varint() {
  for (tag, wire_type, bytes) in [
    (1, WireType::Varint, &[0x08][..]),
    (2, WireType::LengthDelimited, &[0x12][..]),
    (16, WireType::Varint, &[0x80, 0x01][..]),
    (
      MAX_TAG,
      WireType::Extended,
      &[0xff, 0xff, 0xff, 0xff, 0x0f][..],
    ),
  ] {
    let mut reader = Reader::new(bytes);
    assert_eq!(reader.varint32(), Ok(identifier(tag, wire_type)));
    assert!(reader.is_empty());
  }
}

#[test]
fn since_never_panics() {
  let input = [0x0a, 0x03, 0x01, 0x02, 0x03, 0x10, 0x01];
  let before = Reader::new(&input);
  let mut after = before.clone();
  after.take(1).unwrap();
  let inner = after.delimited().unwrap();

  assert_eq!(after.since(&before), &input[..5]);
  assert!(before.since(&before).is_empty());
  // None of these is an earlier state of the reader that it is given to.
  assert!(before.since(&after).is_empty());
  assert!(before.since(&inner).is_empty());
  assert_eq!(inner.since(&before), &input[..4]);
  let other = [0xff; 20];
  assert_eq!(before.since(&Reader::new(&other)), &other[..13]);
  assert!(Reader::new(&other).since(&before).is_empty());
}

/// Field 5 holds a message, whose field 2 holds one byte.
#[test]
fn positions_count_from_the_whole_input() {
  let input = [0x2a, 0x05, 0x08, 0x01, 0x12, 0x01, 0xff];
  let mut outer = Reader::new(&input);
  assert_eq!(outer.key().unwrap().unwrap().tag(), 5);
  let mut message = outer.delimited().unwrap();
  assert_eq!((message.offset(), outer.offset()), (2, 7));
  let key = message.key().unwrap().unwrap();
  assert_eq!((key.tag(), message.offset()), (1, 3));
  message.skip(key).unwrap();
  assert_eq!(message.key().unwrap().unwrap().tag(), 2);
  let mut content = message.delimited().unwrap();
  assert_eq!((content.offset(), content.rest()), (6, &[0xff][..]));
  assert_eq!(content.varint32(), Err(DecodeError::new(UnexpectedEnd, 6)));
  assert_eq!((message.offset(), message.key()), (7, Ok(None)));

  // The same, with field 5 cut before the byte that field 2 holds.
  let input = [0x2a, 0x04, 0x08, 0x01, 0x12, 0x01, 0xff];
  let mut outer = Reader::new(&input);
  outer.key().unwrap();
  let mut message = outer.delimited().unwrap();
  assert_eq!(walk(&mut message), Err(DecodeError::new(UnexpectedEnd, 6)));
  assert_eq!(message.offset(), 6);
}

#[test]
fn a_record_is_kept_whole() {
  let input = [0x08, 0xac, 0x02, 0x12, 0x03, 0x41, 0x64, 0x61, 0x20, 0x01];
  let mut reader = Reader::new(&input);
  for record in [&input[..3], &input[3..8], &input[8..]] {
    let earlier = reader.clone();
    let key = reader.key().unwrap().unwrap();
    reader.skip(key).unwrap();
    assert_eq!(reader.since(&earlier), record);
  }
  assert_eq!(reader.key(), Ok(None));
}
