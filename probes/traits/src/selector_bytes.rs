//! What is wanted of a value, on the wire. The bytes ask no schema, so what is wanted has one
//! encoding under every version of a schema that can name it.
//!
//! A selector begins with a row of bits, `x`:
//!
//! | `x` | What is wanted |
//! |---|---|
//! | 0 | nothing |
//! | 1 | everything, what a later version adds included |
//! | `p << 1` | the fields at the places `p`, each of them whole |
//! | `p << 2 \| 1` | the fields at the places `p`. A second row says of each, in their order, whether a selector of its own follows. Then those follow |
//! | `n << 2 \| 3` | of an interface, by type. The ids of `n` types follow, each as its distance from the one before it. Then the selector for every type that is not named, and one for each of the `n` |
//!
//! A row is written as a varint is, seven bits in a byte and the lowest first, but it has any
//! length. Its last byte is not zero, unless it is the only one.
use crate::{grost::*, groto::Reader};

/// How many selectors may stand inside each other.
const DEPTH: u32 = 100;

/// A selector that can be sent.
pub trait WireSelector: Selector {
  fn write(&self, out: &mut Vec<u8>);
  fn read(r: &mut Reader<'_>, depth: u32) -> Result<Self, DecodeError>;
}
/// Whether a leaf is wanted is a bit in the selector around it, so none is ever sent for it alone.
impl WireSelector for () {
  fn write(&self, out: &mut Vec<u8>) {
    out.push(1)
  }
  fn read(r: &mut Reader<'_>, _: u32) -> Result<Self, DecodeError> {
    match head(r)? {
      Head::Everything => Ok(()),
      _ => Err("a leaf has no parts"),
    }
  }
}
/// What the two functions below ask of a message's selector.
pub trait Fields: WireSelector {
  const NOTHING: Self;
  /// The places of the fields that are wanted. Nobody asks for them where everything is.
  fn places(&self) -> impl Iterator<Item = u32>;
  /// Shows what is wanted of each field, in the order of the places.
  fn each(&self, visit: &mut impl Visit);
  /// Adds all of the field at this place. A place that no field has changes nothing.
  fn insert_place(&mut self, place: u32);
  /// Reads the selector of the field at this place. `false`: no field has this place, and nothing
  /// was read.
  fn read_part(&mut self, place: u32, r: &mut Reader<'_>, depth: u32) -> Result<bool, DecodeError>;
}
pub trait Visit {
  fn field<S: WireSelector>(&mut self, want: Want<'_, S>);
}

pub fn to_vec<S: WireSelector>(sel: &S) -> Vec<u8> {
  let mut out = Vec::new();
  sel.write(&mut out);
  out
}
/// Reads a selector that is the whole of `input`.
pub fn from_slice<S: WireSelector>(input: &[u8]) -> Result<S, DecodeError> {
  let mut r = Reader::new(input);
  let sel = S::read(&mut r, DEPTH)?;
  r.end()?;
  Ok(sel)
}

// --- a row of bits
/// Writes one, given the bits that are set, the lowest first.
struct Row<'o> {
  out: &'o mut Vec<u8>,
  byte: u8,
  /// Which byte that is.
  at: u64,
}
impl<'o> Row<'o> {
  fn new(out: &'o mut Vec<u8>) -> Self {
    Self {
      out,
      byte: 0,
      at: 0,
    }
  }
  fn set(&mut self, bit: u64) {
    while self.at < bit / 7 {
      self.out.push(self.byte | 0x80);
      self.byte = 0;
      self.at += 1;
    }
    self.byte |= 1 << (bit % 7);
  }
  fn end(self) {
    self.out.push(self.byte)
  }
}
/// One in the input.
#[derive(Clone, Copy)]
struct Bits<'de>(&'de [u8]);
impl<'de> Bits<'de> {
  fn read(r: &mut Reader<'de>) -> Result<Self, DecodeError> {
    let start = r.pos();
    while r.take(1)?[0] >= 0x80 {}
    match r.since(start) {
      [_, .., 0] => Err("overlong varint"),
      bytes => Ok(Self(bytes)),
    }
  }
  fn has(self, bit: u64) -> bool {
    let byte = usize::try_from(bit / 7).ok().and_then(|i| self.0.get(i));
    byte.is_some_and(|byte| (byte >> (bit % 7)) & 1 == 1)
  }
  /// The bits that are set from `first` on, the lowest first, counted from there.
  fn ones(self, first: u64) -> impl Iterator<Item = u64> {
    (0u64..)
      .zip(self.0)
      .flat_map(|(i, byte)| {
        (0u64..7)
          .filter(move |bit| (*byte >> *bit) & 1 == 1)
          .map(move |bit| i * 7 + bit)
      })
      .filter(move |bit| *bit >= first)
      .map(move |bit| bit - first)
  }
}

// --- the two directions
/// Counts the fields that have a selector of their own.
struct CountParts(usize);
impl Visit for CountParts {
  fn field<S: WireSelector>(&mut self, want: Want<'_, S>) {
    self.0 += usize::from(matches!(want, Want::Part(_)))
  }
}
/// Writes which of the wanted fields those are.
struct Which<'o> {
  row: Row<'o>,
  rank: u64,
}
impl Visit for Which<'_> {
  fn field<S: WireSelector>(&mut self, want: Want<'_, S>) {
    match want {
      Want::Nothing => return,
      Want::Everything => {}
      Want::Part(_) => self.row.set(self.rank),
    }
    self.rank += 1
  }
}
/// Writes their selectors.
struct Parts<'o>(&'o mut Vec<u8>);
impl Visit for Parts<'_> {
  fn field<S: WireSelector>(&mut self, want: Want<'_, S>) {
    if let Want::Part(part) = want {
      part.write(self.0)
    }
  }
}
/// One pass, and no length has to be known before it.
pub fn write_message<S: Fields>(sel: &S, out: &mut Vec<u8>) {
  if sel.is_all() {
    return out.push(1);
  }
  let mut parts = CountParts(0);
  sel.each(&mut parts);
  let mut x = Row::new(out);
  let flags = if parts.0 == 0 {
    1
  } else {
    x.set(0);
    2
  };
  for place in sel.places() {
    x.set(flags + u64::from(place))
  }
  x.end();
  if parts.0 > 0 {
    let mut which = Which {
      row: Row::new(out),
      rank: 0,
    };
    sel.each(&mut which);
    which.row.end();
    sel.each(&mut Parts(out))
  }
}

/// What a selector begins with.
enum Head<'de> {
  Nothing,
  Everything,
  /// The places stand behind the first bits of `x`.
  Fields {
    x: Bits<'de>,
    flags: u64,
    own: Option<Bits<'de>>,
  },
  ByType(u32),
}
fn head<'de>(r: &mut Reader<'de>) -> Result<Head<'de>, DecodeError> {
  let x = Bits::read(r)?;
  Ok(match (x.0, x.has(0), x.has(1)) {
    ([0], ..) => Head::Nothing,
    ([1], ..) => Head::Everything,
    (_, false, _) => Head::Fields {
      x,
      flags: 1,
      own: None,
    },
    (_, true, false) => {
      let own = Bits::read(r)?;
      let wanted = x.ones(2).count() as u64;
      if own.ones(0).last().is_none_or(|last| last >= wanted) {
        return Err("which fields have a selector of their own");
      }
      Head::Fields {
        x,
        flags: 2,
        own: Some(own),
      }
    }
    (_, true, true) => {
      let mut n = 0u32;
      for bit in x.ones(2) {
        let bit = u32::try_from(bit)
          .ok()
          .and_then(|bit| 1u32.checked_shl(bit));
        n |= bit.ok_or("how many types")?;
      }
      if n == 0 {
        return Err("by type, and no type");
      }
      Head::ByType(n)
    }
  })
}
/// A field that is wanted whole, or not at all, has no selector of its own.
fn inside(r: &Reader<'_>, depth: u32) -> Result<u32, DecodeError> {
  if matches!(r.peek(), Some(0 | 1)) {
    return Err("a part that is nothing or everything");
  }
  deeper(depth)
}
fn deeper(depth: u32) -> Result<u32, DecodeError> {
  depth.checked_sub(1).ok_or("nested too deep")
}
/// The selector of one field.
pub fn read_inside<S: WireSelector>(r: &mut Reader<'_>, depth: u32) -> Result<S, DecodeError> {
  let depth = inside(r, depth)?;
  S::read(r, depth)
}
/// A place that no field has here is that of a field that a later version added, or that this one
/// has let go. Its bit is passed over, and so is its selector.
pub fn read_message<S: Fields>(r: &mut Reader<'_>, depth: u32) -> Result<S, DecodeError> {
  let mut sel = S::NOTHING;
  match head(r)? {
    Head::Nothing => {}
    Head::Everything => return Ok(S::ALL),
    Head::ByType(_) => return Err("a message goes by no type"),
    Head::Fields { x, flags, own } => {
      for (rank, place) in (0u64..).zip(x.ones(flags)) {
        // No message has that many fields.
        let place = u32::try_from(place).unwrap_or(u32::MAX);
        if !own.is_some_and(|own| own.has(rank)) {
          sel.insert_place(place)
        } else if !sel.read_part(place, r, depth)? {
          skip_inside(r, depth)?
        }
      }
    }
  }
  Ok(sel)
}
/// Reads past the selector of a field that this version does not have. It is held to the same form
/// as any other, so that every reader refuses the same bytes.
fn skip_inside(r: &mut Reader<'_>, depth: u32) -> Result<(), DecodeError> {
  let depth = inside(r, depth)?;
  skip(r, depth, false)
}
/// `typed`: this one speaks of one type already.
fn skip(r: &mut Reader<'_>, depth: u32, typed: bool) -> Result<(), DecodeError> {
  match head(r)? {
    Head::Nothing | Head::Everything | Head::Fields { own: None, .. } => Ok(()),
    Head::Fields { own: Some(own), .. } => own.ones(0).try_for_each(|_| skip_inside(r, depth)),
    Head::ByType(_) if typed => Err("by type, of one type"),
    Head::ByType(n) => {
      let mut id = 0u32;
      for _ in 0..n {
        id = match r.varint32()? {
          0 => return Err("a type that comes twice"),
          step => id.checked_add(step).ok_or("a type's id")?,
        };
      }
      let depth = deeper(depth)?;
      let rest = r.peek();
      skip(r, depth, true)?;
      for _ in 0..n {
        if matches!(rest, Some(0 | 1)) && r.peek() == rest {
          return Err("a type that is wanted as every other");
        }
        skip(r, depth, true)?
      }
      Ok(())
    }
  }
}
