use core::{cell::Cell, mem::MaybeUninit};
use std::{boxed::Box, vec::Vec};

use packvec::BytesMutN;

use super::*;
use crate::{
  codec::{Decode, Whole},
  context::Common,
  groto::{
    Key,
    encoding::Varint,
    field::{self, Form, Head, finish_field, read_fields},
  },
  limits::Limits,
  marker::{BytesMarker, NullMarker, ScalarMarker},
  shape::{Never, Selectable, ascending},
};

type Number = ScalarMarker<u32, Varint>;

/// One field.
struct Id(u32);

const ID: Head = Head::field::<Number>(1);

impl Body for Id {
  fn body_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    field::len::<Number, _, _>(&ID, Some(&self.0), &Whole, cx)
  }

  fn encode_body(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    field::put::<Number, _, _>(&ID, Some(&self.0), &Whole, out, cx)
  }
}

fn memory<const N: usize>() -> [MaybeUninit<u8>; N] {
  [MaybeUninit::uninit(); N]
}

#[test]
fn the_entry_points() {
  const BYTES: [u8; 3] = [0x08, 0xac, 0x02];
  let (message, context) = (Id(300), Context::default());
  assert_eq!(encoded_len(&message, &context), 3);

  let mut room = memory::<11>();
  let front = room.as_ptr().addr();
  let written = encode(&message, &mut room, &context).unwrap();
  assert_eq!((&*written, written.as_ptr().addr()), (&BYTES[..], front));

  let no_room = Err(EncodeError::NoRoom(NoRoom::new(3, 2)));
  let mut room = memory::<2>();
  assert_eq!(
    encode(&message, &mut room, &context).map(|w| w.len()),
    no_room
  );

  let mut bytes = [0; 8];
  let mut slot = &mut bytes[..];
  assert_eq!(encode_to(&message, &mut slot, &context), Ok(3));
  assert_eq!(slot.len(), 5);
  assert_eq!(bytes[..3], BYTES);

  let mut bytes = [9; 2];
  let mut slot = &mut bytes[..];
  assert_eq!(encode_to(&message, &mut slot, &context), no_room);
  assert_eq!(slot.len(), 2);
  assert_eq!(bytes, [9; 2]);

  let mut buffer = Vec::from(*b"abc");
  append(&message, &mut buffer, &context).unwrap();
  assert_eq!(buffer[..3], *b"abc");
  assert_eq!(buffer[3..], BYTES);

  assert_eq!(to_vec(&message, &context).unwrap(), BYTES);
}

/// A message that says one length, and writes another.
struct Lies {
  says: usize,
  writes: usize,
  /// Keeps a length in the first pass that nothing asks for in the second one.
  keeps: bool,
}

impl Body for Lies {
  fn body_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    if self.keeps {
      cx.measure(|_| 0);
    }
    self.says
  }

  fn encode_body(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    for _ in 0..self.writes {
      out.put(&[7])?;
    }
    Ok(())
  }
}

#[test]
fn a_message_that_lies() {
  let context = Context::default();
  let lies = |says, writes| Lies {
    says,
    writes,
    keeps: false,
  };
  let keeps = Lies {
    says: 2,
    writes: 2,
    keeps: true,
  };
  for message in [lies(2, 3), lies(3, 2), keeps] {
    let mismatch = Err(EncodeError::SizeMismatch);
    let mut room = memory::<16>();
    assert_eq!(
      encode(&message, &mut room, &context).map(|w| w.len()),
      mismatch.map(|()| 0)
    );

    let mut bytes = [0; 16];
    let mut slot = &mut bytes[..];
    assert_eq!(
      encode_to(&message, &mut slot, &context),
      mismatch.map(|()| 0)
    );
    assert_eq!(slot.len(), 16);

    let mut buffer = Vec::from(*b"ab");
    assert_eq!(append(&message, &mut buffer, &context), mismatch);
    assert_eq!(buffer, b"ab");

    assert_eq!(
      to_vec(&message, &context).map(|bytes| bytes.len()),
      mismatch.map(|()| 0)
    );
  }
}

/// One word has no room for a pointer to a block, so this buffer cannot grow.
#[test]
fn a_buffer_that_cannot_grow() {
  type Word = BytesMutN<{ size_of::<usize>() }>;
  const ALL: usize = Word::INLINE_CAPACITY;
  let context = Context::default();
  let lies = |says, writes| Lies {
    says,
    writes,
    keeps: false,
  };

  let mut buffer = Word::new();
  assert_eq!(
    append(&lies(ALL, ALL + 1), &mut buffer, &context),
    Err(EncodeError::SizeMismatch)
  );
  assert!(buffer.is_empty());

  // The same bytes from a message that says so: now the buffer is too small.
  assert_eq!(
    append(&lies(ALL + 1, ALL + 1), &mut buffer, &context),
    Err(EncodeError::NoRoom(NoRoom::new(1, 0)))
  );
  assert!(buffer.is_empty());
}

/// Writes two bytes, and then asks whether there is room for more.
struct Asks(Cell<bool>);

impl Body for Asks {
  fn body_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
    2
  }

  fn encode_body(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    out.put(&[1, 2])?;
    self.0.set(out.put(&[0; 8]).is_ok());
    Ok(())
  }
}

/// A message gets the memory that it asked for, and none behind it.
#[test]
fn the_window_is_as_long_as_the_message_said() {
  let context = Context::default();
  let asks = Asks(Cell::new(true));
  let mut room = memory::<16>();
  assert_eq!(encode(&asks, &mut room, &context).map(|w| w.len()), Ok(2));
  assert!(!asks.0.get());

  asks.0.set(true);
  let mut bytes = [0xaa; 16];
  let mut slot = &mut bytes[..];
  assert_eq!(encode_to(&asks, &mut slot, &context), Ok(2));
  assert!(!asks.0.get());
  assert_eq!(bytes[2..], [0xaa; 14]);
}

/// A message that may hold another one of its kind.
struct Node(Option<Box<Node>>);

const NEXT: Head = Head::field::<BytesMarker>(1);

impl Body for Node {
  fn body_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    match &self.0 {
      Some(next) => NEXT.as_bytes().len() + cx.delimited(|cx| next.body_len(cx)),
      None => 0,
    }
  }

  fn encode_body(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    let Some(next) = &self.0 else {
      return Ok(());
    };
    out.put(NEXT.as_bytes())?;
    cx.delimited(out, |out, cx| next.encode_body(out, cx))
  }
}

impl<'de> DecodeBody<'de> for Node {
  fn decode_body(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let mut next = None;
    while let Some(key) = r.key()? {
      if key.identifier() == NEXT.identifier() {
        next = Some(Box::new(cx.nested(r, Node::decode_body)?));
      } else {
        r.skip(key)?;
      }
    }
    Ok(Self(next))
  }
}

/// How many messages stand in a message, one beside the other.
struct Many(usize);

impl<'de> DecodeBody<'de> for Many {
  fn decode_body(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let mut many = 0;
    while r.key()?.is_some() {
      cx.nested(r, Node::decode_body)?;
      many += 1;
    }
    Ok(Self(many))
  }
}

/// A chain of so many messages.
fn chain(of: usize) -> Node {
  (1..of).fold(Node(None), |node, _| Node(Some(Box::new(node))))
}

#[test]
fn depth() {
  let context = Context::default();
  for (of, refused) in [(101, None), (102, Some(DecodeErrorKind::DepthLimit))] {
    let bytes = to_vec(&chain(of), &context).unwrap();
    let read = decode::<Node>(&bytes, &context);
    assert_eq!(read.err().map(|error| error.kind()), refused, "{of}");
  }

  // Each level is given back, so any number can stand side by side.
  let bytes = [0x0a, 0x00].repeat(300);
  assert_eq!(decode::<Many>(&bytes, &context).map(|many| many.0), Ok(300));
}

crate::message_selector! {
  /// What is wanted of a [`Wide`].
  tagged WideSelector [] WideIndex 1 {
    next want_next set_next: WideSelector = Next 0,
    filler want_filler set_filler: () = Filler 1,
  }
}

/// A message of `N` bytes and a pointer, which may hold another one of its kind. It is read in the form
/// that a derive writes, because that form says how much of the stack a message takes.
struct Wide<const N: usize> {
  next: Option<Box<Wide<N>>>,
  filler: Filler<N>,
}

/// Bytes that nobody sends. Then they are zero.
struct Filler<const N: usize>([u8; N]);

impl<'de, const N: usize> Decode<'de, Groto, BytesMarker> for Filler<N> {
  fn null(_: usize, _: &mut DecodeCx<'_, Groto>) -> Result<Option<Self>, DecodeError> {
    Ok(Some(Self([0; N])))
  }

  fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let bytes = r.delimited()?;
    let exact = bytes.rest().try_into().map(Self);
    exact.map_err(|_| DecodeError::new(DecodeErrorKind::LengthMismatch, bytes.offset()))
  }
}

impl<const N: usize> Selectable for Wide<N> {
  type Selector = WideSelector;
  type Null = Never;
}

impl<const N: usize> Message for Wide<N> {
  type Index = WideIndex;
  const NAME: &'static str = "Wide";
  const TAGS: &'static [u32] = ascending(&[1, 2]);

  fn selects(sel: &WideSelector, field: WideIndex) -> bool {
    sel.contains(field)
  }
}

impl<const N: usize> Wide<N> {
  fn read(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut next = None;
    let mut filler = None;
    if let Some(Self {
      next: old_next,
      filler: old_filler,
    }) = old
    {
      next = Some(old_next);
      filler = Some(old_filler);
    }
    let field_of = |key: Key| match key.identifier() {
      0x0a => Some((WideIndex::Next, Form::Value)),
      0x12 => Some((WideIndex::Filler, Form::Value)),
      _ => None,
    };
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      WideIndex::Next => record.value::<NullMarker<ObjectMarker<Self>>, _>(&mut next),
      WideIndex::Filler => record.value::<BytesMarker, _>(&mut filler),
    })?;
    Ok(Self {
      next: finish_field::<NullMarker<ObjectMarker<Self>>, _, _>(next, "Wide.next", at, cx)?,
      filler: finish_field::<BytesMarker, _, _>(filler, "Wide.filler", at, cx)?,
    })
  }
}

impl<'de, const N: usize> DecodeBody<'de> for Wide<N> {
  fn decode_body(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    Self::read(None, r, cx)
  }

  fn merge_body(
    self,
    r: &mut Reader<'de>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    Self::read(Some(self), r, cx)
  }
}

crate::groto_codec! {
  read ['de, const N: usize] 'de Wide<N> as Wide<N>;
}

/// So many messages, each inside the one before it, and nothing else in them.
fn nested(count: usize) -> Vec<u8> {
  let mut body = Vec::new();
  for _ in 0..count {
    let mut outer = NEXT.as_bytes().to_vec();
    outer.extend_from_slice(&varing::encode_u32_varint(
      u32::try_from(body.len()).unwrap(),
    ));
    outer.append(&mut body);
    body = outer;
  }
  body
}

/// How many messages stand inside `message`.
fn below<const N: usize>(message: &Wide<N>) -> usize {
  assert_eq!(message.filler.0, [0; N]);
  let mut next = &message.next;
  let mut count = 0;
  while let Some(message) = next {
    count += 1;
    next = &message.next;
  }
  count
}

#[test]
fn a_message_counts_by_its_size() {
  let context = |depth| {
    let limits = Limits::DEFAULT.with_depth(depth);
    Context::default().with_common(Common::default().with_limits(limits))
  };
  // A type of 3 KiB counts three times.
  let read =
    |count| decode::<Wide<{ (3 << 10) - 16 }>>(&nested(count), &context(6)).map(|m| below(&m));
  assert_eq!(read(2), Ok(2));
  // The third one, where its length stands.
  assert_eq!(
    read(3),
    Err(DecodeError::new(DecodeErrorKind::DepthLimit, 5))
  );
  let read = |count| decode::<Wide<100>>(&nested(count), &context(6)).map(|m| below(&m));
  assert_eq!(read(6), Ok(6));
  assert_eq!(read(7).unwrap_err().kind(), DecodeErrorKind::DepthLimit);
}

#[cfg(feature = "std")]
crate::message_selector! {
  /// Of a message with 128 fields of its own kind, of which a chain needs one.
  tagged ManySelector [] ManyIndex 17 {
    f0 want_f0 set_f0: ManySelector = F0 0,
    f1 want_f1 set_f1: ManySelector = F1 1,
    f2 want_f2 set_f2: ManySelector = F2 2,
    f3 want_f3 set_f3: ManySelector = F3 3,
    f4 want_f4 set_f4: ManySelector = F4 4,
    f5 want_f5 set_f5: ManySelector = F5 5,
    f6 want_f6 set_f6: ManySelector = F6 6,
    f7 want_f7 set_f7: ManySelector = F7 7,
    f8 want_f8 set_f8: ManySelector = F8 8,
    f9 want_f9 set_f9: ManySelector = F9 9,
    f10 want_f10 set_f10: ManySelector = F10 10,
    f11 want_f11 set_f11: ManySelector = F11 11,
    f12 want_f12 set_f12: ManySelector = F12 12,
    f13 want_f13 set_f13: ManySelector = F13 13,
    f14 want_f14 set_f14: ManySelector = F14 14,
    f15 want_f15 set_f15: ManySelector = F15 15,
    f16 want_f16 set_f16: ManySelector = F16 16,
    f17 want_f17 set_f17: ManySelector = F17 17,
    f18 want_f18 set_f18: ManySelector = F18 18,
    f19 want_f19 set_f19: ManySelector = F19 19,
    f20 want_f20 set_f20: ManySelector = F20 20,
    f21 want_f21 set_f21: ManySelector = F21 21,
    f22 want_f22 set_f22: ManySelector = F22 22,
    f23 want_f23 set_f23: ManySelector = F23 23,
    f24 want_f24 set_f24: ManySelector = F24 24,
    f25 want_f25 set_f25: ManySelector = F25 25,
    f26 want_f26 set_f26: ManySelector = F26 26,
    f27 want_f27 set_f27: ManySelector = F27 27,
    f28 want_f28 set_f28: ManySelector = F28 28,
    f29 want_f29 set_f29: ManySelector = F29 29,
    f30 want_f30 set_f30: ManySelector = F30 30,
    f31 want_f31 set_f31: ManySelector = F31 31,
    f32 want_f32 set_f32: ManySelector = F32 32,
    f33 want_f33 set_f33: ManySelector = F33 33,
    f34 want_f34 set_f34: ManySelector = F34 34,
    f35 want_f35 set_f35: ManySelector = F35 35,
    f36 want_f36 set_f36: ManySelector = F36 36,
    f37 want_f37 set_f37: ManySelector = F37 37,
    f38 want_f38 set_f38: ManySelector = F38 38,
    f39 want_f39 set_f39: ManySelector = F39 39,
    f40 want_f40 set_f40: ManySelector = F40 40,
    f41 want_f41 set_f41: ManySelector = F41 41,
    f42 want_f42 set_f42: ManySelector = F42 42,
    f43 want_f43 set_f43: ManySelector = F43 43,
    f44 want_f44 set_f44: ManySelector = F44 44,
    f45 want_f45 set_f45: ManySelector = F45 45,
    f46 want_f46 set_f46: ManySelector = F46 46,
    f47 want_f47 set_f47: ManySelector = F47 47,
    f48 want_f48 set_f48: ManySelector = F48 48,
    f49 want_f49 set_f49: ManySelector = F49 49,
    f50 want_f50 set_f50: ManySelector = F50 50,
    f51 want_f51 set_f51: ManySelector = F51 51,
    f52 want_f52 set_f52: ManySelector = F52 52,
    f53 want_f53 set_f53: ManySelector = F53 53,
    f54 want_f54 set_f54: ManySelector = F54 54,
    f55 want_f55 set_f55: ManySelector = F55 55,
    f56 want_f56 set_f56: ManySelector = F56 56,
    f57 want_f57 set_f57: ManySelector = F57 57,
    f58 want_f58 set_f58: ManySelector = F58 58,
    f59 want_f59 set_f59: ManySelector = F59 59,
    f60 want_f60 set_f60: ManySelector = F60 60,
    f61 want_f61 set_f61: ManySelector = F61 61,
    f62 want_f62 set_f62: ManySelector = F62 62,
    f63 want_f63 set_f63: ManySelector = F63 63,
    f64 want_f64 set_f64: ManySelector = F64 64,
    f65 want_f65 set_f65: ManySelector = F65 65,
    f66 want_f66 set_f66: ManySelector = F66 66,
    f67 want_f67 set_f67: ManySelector = F67 67,
    f68 want_f68 set_f68: ManySelector = F68 68,
    f69 want_f69 set_f69: ManySelector = F69 69,
    f70 want_f70 set_f70: ManySelector = F70 70,
    f71 want_f71 set_f71: ManySelector = F71 71,
    f72 want_f72 set_f72: ManySelector = F72 72,
    f73 want_f73 set_f73: ManySelector = F73 73,
    f74 want_f74 set_f74: ManySelector = F74 74,
    f75 want_f75 set_f75: ManySelector = F75 75,
    f76 want_f76 set_f76: ManySelector = F76 76,
    f77 want_f77 set_f77: ManySelector = F77 77,
    f78 want_f78 set_f78: ManySelector = F78 78,
    f79 want_f79 set_f79: ManySelector = F79 79,
    f80 want_f80 set_f80: ManySelector = F80 80,
    f81 want_f81 set_f81: ManySelector = F81 81,
    f82 want_f82 set_f82: ManySelector = F82 82,
    f83 want_f83 set_f83: ManySelector = F83 83,
    f84 want_f84 set_f84: ManySelector = F84 84,
    f85 want_f85 set_f85: ManySelector = F85 85,
    f86 want_f86 set_f86: ManySelector = F86 86,
    f87 want_f87 set_f87: ManySelector = F87 87,
    f88 want_f88 set_f88: ManySelector = F88 88,
    f89 want_f89 set_f89: ManySelector = F89 89,
    f90 want_f90 set_f90: ManySelector = F90 90,
    f91 want_f91 set_f91: ManySelector = F91 91,
    f92 want_f92 set_f92: ManySelector = F92 92,
    f93 want_f93 set_f93: ManySelector = F93 93,
    f94 want_f94 set_f94: ManySelector = F94 94,
    f95 want_f95 set_f95: ManySelector = F95 95,
    f96 want_f96 set_f96: ManySelector = F96 96,
    f97 want_f97 set_f97: ManySelector = F97 97,
    f98 want_f98 set_f98: ManySelector = F98 98,
    f99 want_f99 set_f99: ManySelector = F99 99,
    f100 want_f100 set_f100: ManySelector = F100 100,
    f101 want_f101 set_f101: ManySelector = F101 101,
    f102 want_f102 set_f102: ManySelector = F102 102,
    f103 want_f103 set_f103: ManySelector = F103 103,
    f104 want_f104 set_f104: ManySelector = F104 104,
    f105 want_f105 set_f105: ManySelector = F105 105,
    f106 want_f106 set_f106: ManySelector = F106 106,
    f107 want_f107 set_f107: ManySelector = F107 107,
    f108 want_f108 set_f108: ManySelector = F108 108,
    f109 want_f109 set_f109: ManySelector = F109 109,
    f110 want_f110 set_f110: ManySelector = F110 110,
    f111 want_f111 set_f111: ManySelector = F111 111,
    f112 want_f112 set_f112: ManySelector = F112 112,
    f113 want_f113 set_f113: ManySelector = F113 113,
    f114 want_f114 set_f114: ManySelector = F114 114,
    f115 want_f115 set_f115: ManySelector = F115 115,
    f116 want_f116 set_f116: ManySelector = F116 116,
    f117 want_f117 set_f117: ManySelector = F117 117,
    f118 want_f118 set_f118: ManySelector = F118 118,
    f119 want_f119 set_f119: ManySelector = F119 119,
    f120 want_f120 set_f120: ManySelector = F120 120,
    f121 want_f121 set_f121: ManySelector = F121 121,
    f122 want_f122 set_f122: ManySelector = F122 122,
    f123 want_f123 set_f123: ManySelector = F123 123,
    f124 want_f124 set_f124: ManySelector = F124 124,
    f125 want_f125 set_f125: ManySelector = F125 125,
    f126 want_f126 set_f126: ManySelector = F126 126,
    f127 want_f127 set_f127: ManySelector = F127 127,
  }
}

/// Under the default limits, a release build needs no more than 1 MiB of stack for whatever stands
/// inside the outermost message. [`Limits::with_depth`] promises it.
#[test]
#[cfg(feature = "std")]
#[cfg_attr(debug_assertions, ignore = "a debug build needs more")]
#[cfg_attr(miri, ignore)]
fn the_stack_that_depth_needs() {
  fn as_deep_as_the_limit<const N: usize>() {
    let count = Limits::DEFAULT.depth() as usize / size_of::<Wide<N>>().div_ceil(1 << 10);
    let context = Context::default();
    let message = decode::<Wide<N>>(&nested(count), &context).unwrap();
    assert_eq!(below(&message), count);
    assert!(decode::<Wide<N>>(&nested(count + 1), &context).is_err());
  }

  let read = || {
    as_deep_as_the_limit::<100>();
    as_deep_as_the_limit::<{ (1 << 10) - 16 }>();
    as_deep_as_the_limit::<{ (2 << 10) - 16 }>();
    as_deep_as_the_limit::<{ 20 << 10 }>();
    let mut chain = [0x41, 0x01].repeat(100);
    chain.push(0x02);
    let context = Context::default();
    let (sel, unknown) = crate::groto::selector::decode::<ManySelector>(&chain, &context).unwrap();
    assert!(unknown.is_none());
    assert_eq!(crate::groto::selector::to_vec(&sel.clone()).unwrap(), chain);
  };
  std::thread::Builder::new()
    .stack_size(1 << 20)
    .spawn(read)
    .unwrap()
    .join()
    .unwrap();
}
