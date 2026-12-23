use core::{cell::Cell, mem::MaybeUninit};
use std::{boxed::Box, vec::Vec};

use packvec::BytesMutN;

use super::*;
use crate::{
  codec::Whole,
  error::DecodeErrorKind,
  groto::{
    encoding::Varint,
    field::{self, Head},
  },
  marker::{BytesMarker, ScalarMarker},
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
