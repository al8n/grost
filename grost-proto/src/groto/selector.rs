//! A selector on the wire.
//!
//! It is no message, and has no tags. It stands by itself, or as the content of a field of bytes. A
//! *row of bits* is written as a varint is, seven bits in a byte and the lowest first, but it has any
//! length. A selector begins with one, `x`:
//!
//! | `x` | What is wanted | What follows |
//! |---|---|---|
//! | 0 | nothing | |
//! | 1 | everything, what a later version adds included | |
//! | `2p` | the fields at the places `p`, each of them whole | |
//! | `4p + 1` | the fields at the places `p` | a second row, with one bit for each of those fields in the order of their places: 1 where a selector of its own follows. Then those selectors, in the same order |
//! | `4n + 3` | of an interface, by type | the ids of `n` types in ascending order, each a varint of 32 bits: its distance from the one before it, and the first from 0. Then the selector for every type that is not named, and one for each of the `n` |
//!
//! No rule asks how many fields a message has. So what is wanted has one encoding under every version
//! of a schema that can name it, and every reader refuses the same bytes, whatever it knows.

#[cfg(not(any(feature = "std", feature = "alloc")))]
use core::marker::PhantomData;
use core::{convert::Infallible, fmt, mem::MaybeUninit};
#[cfg(any(feature = "std", feature = "alloc"))]
use std::vec::Vec;

use super::{Context, Groto, Out, Reader, message::exactly};
use crate::{
  alloc::{Allocator, Global},
  context::DecodeCx,
  error::{DecodeError, DecodeErrorKind, EncodeError, NoRoom},
  selector::{Hold, Places, Selector, Want},
  window::Tail,
};

#[cfg(test)]
mod tests;

/// A selector that can be written to the wire. A function that writes one asks for it, and calls
/// [`encode`] or [`append`].
///
/// The selector of a message whose tags are declared has it, and that of a leaf.
pub trait WireSelector: Selector {
  /// How many bytes [`write`](Self::write) writes.
  #[doc(hidden)]
  fn encoded_len(&self) -> usize;

  /// Writes it.
  ///
  /// A field that is known, with nothing known inside it, has no bytes. See [`decode`] for what
  /// follows from that.
  ///
  /// # Errors
  ///
  /// Those of the writer.
  #[doc(hidden)]
  fn write(&self, out: &mut Out<'_>) -> Result<(), EncodeError>;

  /// Whether it is written as *nothing*. It can want a field for all that, one in which nothing is
  /// known.
  #[doc(hidden)]
  fn says_nothing(&self) -> bool;
}

/// A selector that can be read from the wire, taking its memory and that of its report from `A`.
/// A function that reads one asks for it, and calls [`decode`] or [`decode_in`].
pub trait ReadSelector<A: Allocator + Clone = Global>: WireSelector {
  /// Reads one where the reader stands, and nothing behind it, in place of this one. What is not known
  /// of it goes to the end of `unknown`: a new one, or that of the selector around this one. After an
  /// error neither means anything, though this one is a selector still.
  ///
  /// # Errors
  ///
  /// - [`UnexpectedEnd`](DecodeErrorKind::UnexpectedEnd),
  ///   [`OverlongVarint`](DecodeErrorKind::OverlongVarint) and
  ///   [`IntegerOverflow`](DecodeErrorKind::IntegerOverflow) where the row or the number begins;
  /// - [`InvalidSelector`](DecodeErrorKind::InvalidSelector) where the second row begins that is zero
  ///   or speaks of more fields than the first one names, where an id is one that was there before, and
  ///   otherwise where the selector begins that breaks a rule;
  /// - [`DepthLimit`](DecodeErrorKind::DepthLimit) where a selector begins that stands inside too many
  ///   others;
  /// - [`MemoryLimit`](DecodeErrorKind::MemoryLimit) where a selector begins that takes too much, or
  ///   whose report does;
  /// - [`OutOfMemory`](DecodeErrorKind::OutOfMemory) when the allocator has no memory for a part or
  ///   for the report.
  #[doc(hidden)]
  fn read(
    &mut self,
    r: &mut Reader<'_>,
    unknown: &mut UnknownPart<A>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<(), DecodeError>;

  /// Reads the own selector of a field into `held`, which stands beside the field's bit. It is neither
  /// nothing nor everything, because the bit says that. It is one level deeper, and where it takes a
  /// box its size in memory is charged before there is room for it.
  ///
  /// It is read where it stays. So a level takes little of the stack, however many fields the message
  /// has.
  ///
  /// # Errors
  ///
  /// As for [`read`](Self::read).
  #[doc(hidden)]
  fn read_own<H: Hold<Self, A>>(
    held: &mut H,
    r: &mut Reader<'_>,
    unknown: &mut UnknownPart<A>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<(), DecodeError> {
    let at = begin_own(r)?;
    let read = cx.deeper::<(), _>(at, |cx| {
      held.hold_all(at, cx.budget())?.read(r, unknown, cx)
    });
    if read.is_err() {
      // The bit beside it is not set. A part would make of the selector one that equals none.
      *held = H::WHOLE;
    }
    read
  }
}

mod sealed {
  pub trait Sealed {}

  impl<A: crate::alloc::Allocator + Clone> Sealed for A {}
}

/// Type-equality witness (`Self == T`) used by [`message_selector!`](crate::message_selector)
/// when reading a field whose held storage fixes its allocator.
#[doc(hidden)]
pub trait SameAlloc<T: Allocator + Clone>: sealed::Sealed + Allocator + Clone {
  /// Reads a field's selector into `held` using `T`'s [`ReadSelector`] implementation.
  ///
  /// # Errors
  ///
  /// As for [`ReadSelector::read_own`].
  fn read_held<S, H>(
    held: &mut H,
    r: &mut Reader<'_>,
    unknown: &mut UnknownPart<Self>,
    cx: &mut DecodeCx<'_, Groto, Self>,
  ) -> Result<(), DecodeError>
  where
    S: ReadSelector<T>,
    H: Hold<S, Self>;
}

impl<A: Allocator + Clone> SameAlloc<A> for A {
  #[inline]
  fn read_held<S, H>(
    held: &mut H,
    r: &mut Reader<'_>,
    unknown: &mut UnknownPart<Self>,
    cx: &mut DecodeCx<'_, Groto, Self>,
  ) -> Result<(), DecodeError>
  where
    S: ReadSelector<Self>,
    H: Hold<S, Self>,
  {
    S::read_own(held, r, unknown, cx)
  }
}

/// Whether a leaf is wanted is a bit in the selector around it. By itself it is always everything.
impl WireSelector for () {
  #[inline]
  fn encoded_len(&self) -> usize {
    1
  }

  #[inline]
  fn write(&self, out: &mut Out<'_>) -> Result<(), EncodeError> {
    out.put(&[1])
  }

  #[inline]
  fn says_nothing(&self) -> bool {
    false
  }
}

impl<A: Allocator + Clone> ReadSelector<A> for () {
  /// It has one row. What stands behind another one than that is not looked at.
  fn read(
    &mut self,
    r: &mut Reader<'_>,
    _: &mut UnknownPart<A>,
    _: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<(), DecodeError> {
    let at = r.offset();
    match Bits::read(r)?.0 {
      [1] => Ok(()),
      _ => Err(invalid(at)),
    }
  }

  /// A leaf has no parts. That is said before anything is read.
  fn read_own<H: Hold<Self, A>>(
    _: &mut H,
    r: &mut Reader<'_>,
    _: &mut UnknownPart<A>,
    _: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<(), DecodeError> {
    Err(invalid(r.offset()))
  }
}

/// What a selector names and this program does not know.
///
/// It is a selector on the wire: the one that was read, without everything that is known. Whoever sent
/// that one reads this with its own type, and knows every place in it. It speaks of places that were
/// named. A newer caller that wants everything, of a message or of one field, gets what this program
/// has, and is told nothing.
///
/// It takes no memory where everything is known. Otherwise it is one buffer in `A`. What it holds is
/// no longer than what was read, and each room that it makes is charged to the memory limit.
#[derive(Clone)]
#[must_use = "whoever sent the selector does not know that a part of it was passed over"]
pub struct UnknownPart<A: Allocator = Global> {
  /// Empty where everything is known.
  #[cfg(any(feature = "std", feature = "alloc"))]
  bytes: Vec<u8, A>,
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  any: bool,
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  _alloc: PhantomData<A>,
}

impl Default for UnknownPart {
  #[inline]
  fn default() -> Self {
    Self::new_in(crate::alloc::global())
  }
}

impl<A: Allocator> fmt::Debug for UnknownPart<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      f.debug_struct("UnknownPart")
        .field("bytes", &self.bytes)
        .finish()
    }
    #[cfg(not(any(feature = "std", feature = "alloc")))]
    {
      f.debug_struct("UnknownPart")
        .field("any", &self.any)
        .finish()
    }
  }
}

impl<A: Allocator> PartialEq for UnknownPart<A> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      self.bytes == other.bytes
    }
    #[cfg(not(any(feature = "std", feature = "alloc")))]
    {
      self.any == other.any
    }
  }
}

impl<A: Allocator> Eq for UnknownPart<A> {}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<A: Allocator> UnknownPart<A> {
  #[inline]
  fn new_in(alloc: A) -> Self {
    Self {
      bytes: Vec::new_in(alloc),
    }
  }

  /// Whether everything is known. Then what was read is written back as it came.
  #[inline]
  pub const fn is_none(&self) -> bool {
    self.bytes.is_empty()
  }

  /// The selector. `00`, *nothing*, where everything is known.
  ///
  /// It needs a heap. Without one there is [`is_none`](Self::is_none) alone. That is enough to refuse a
  /// request, and too little to go on and say what was left out.
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline]
  pub fn as_bytes(&self) -> &[u8] {
    if self.bytes.is_empty() {
      &[0]
    } else {
      &self.bytes
    }
  }

  /// Grows when something is added.
  #[inline]
  const fn len(&self) -> usize {
    self.bytes.len()
  }

  /// Adds a selector that begins at `at` in the input.
  fn push(
    &mut self,
    selector: &[u8],
    at: usize,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<(), DecodeError> {
    cx.budget().make_room(&mut self.bytes, selector.len(), at)?;
    self.bytes.extend_from_slice(selector);
    Ok(())
  }

  /// Puts the rows of one level in front of what stands behind `start`, which are the selectors of its
  /// fields. `named` gives each place, and whether a selector of its own stands there.
  fn put_rows(
    &mut self,
    start: usize,
    last: LastBits,
    named: impl Iterator<Item = (u64, bool)>,
    at: usize,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<(), DecodeError> {
    let (first, second) = last.lens();
    let len = first + second;
    cx.budget().make_room(&mut self.bytes, len, at)?;
    let end = self.bytes.len();
    self.bytes.resize(end + len, 0);
    self.bytes.copy_within(start..end, start + len);

    let (x, own) = self.bytes[start..start + len].split_at_mut(first);
    for row in [&mut *x, &mut *own] {
      row.fill(0x80);
      if let Some(last) = row.last_mut() {
        *last = 0;
      }
    }
    let set = |row: &mut [u8], bit: u64| row[byte_of(bit)] |= 1 << (bit % 7);
    if second > 0 {
      set(x, 0);
    }
    for (rank, (place, part)) in (0_u64..).zip(named) {
      set(x, place + last.flags());
      if part {
        set(own, rank);
      }
    }
    Ok(())
  }
}

#[cfg(not(any(feature = "std", feature = "alloc")))]
impl<A: Allocator> UnknownPart<A> {
  #[inline]
  fn new_in(_: A) -> Self {
    Self {
      any: false,
      _alloc: PhantomData,
    }
  }

  /// Whether everything is known. Then what was read is written back as it came.
  #[inline]
  pub const fn is_none(&self) -> bool {
    !self.any
  }

  #[inline]
  const fn len(&self) -> usize {
    self.any as usize
  }

  #[inline]
  fn push(
    &mut self,
    _: &[u8],
    _: usize,
    _: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<(), DecodeError> {
    self.any = true;
    Ok(())
  }

  #[inline]
  fn put_rows(
    &mut self,
    _: usize,
    _: LastBits,
    _: impl Iterator<Item = (u64, bool)>,
    _: usize,
    _: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<(), DecodeError> {
    self.any = true;
    Ok(())
  }
}

/// Writes the selector to the front of `out`, and gives back what was written.
///
/// # Errors
///
/// [`NoRoom`](EncodeError::NoRoom) when `out` is shorter than the selector, and
/// [`SizeMismatch`](EncodeError::SizeMismatch) when it writes another number of bytes than it said.
pub fn encode<'b, S: WireSelector>(
  sel: &S,
  out: &'b mut [MaybeUninit<u8>],
) -> Result<&'b mut [u8], EncodeError> {
  let len = sel.encoded_len();
  let room = out.len();
  let memory = out.get_mut(..len).ok_or(NoRoom::new(len, room))?;
  Out::fill(memory, |out| exactly(len, out, |out| sel.write(out)))
}

/// Writes the selector behind what `buf` holds.
///
/// # Errors
///
/// As for [`encode`]. After an error `buf` has the length that it had.
///
/// # Panics
///
/// As [`Window::append`](crate::window::Window::append) does.
pub fn append<S: WireSelector, B: Tail + ?Sized>(sel: &S, buf: &mut B) -> Result<(), EncodeError> {
  let len = sel.encoded_len();
  Out::append(buf, len, |out| exactly(len, out, |out| sel.write(out)))
}

/// The selector in a vector of its own.
///
/// # Errors
///
/// As for [`append`].
///
/// # Panics
///
/// As [`append`] does.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub fn to_vec<S: WireSelector>(sel: &S) -> Result<Vec<u8>, EncodeError> {
  let mut out = Vec::new();
  append(sel, &mut out)?;
  Ok(out)
}

/// The selector as this program knows it, and what it does not know of it, over the default
/// allocator.
///
/// Where everything is known, the selector is written back as it came, byte for byte. Otherwise it is
/// written as less: a field that is known, with nothing known inside it, has no bytes. Then keep
/// `input`, and take that as a key, and send that on, and not what [`append`] makes of the selector. In
/// memory the value itself is a key, because it tells the two apart.
///
/// # Errors
///
/// - [`UnexpectedEnd`](DecodeErrorKind::UnexpectedEnd),
///   [`OverlongVarint`](DecodeErrorKind::OverlongVarint) and
///   [`IntegerOverflow`](DecodeErrorKind::IntegerOverflow) for a number that breaks a rule of varints;
/// - [`InvalidSelector`](DecodeErrorKind::InvalidSelector) for everything else that is no selector, bytes
///   behind the end included;
/// - [`DepthLimit`](DecodeErrorKind::DepthLimit) where a selector begins that stands inside too many
///   others;
/// - [`MemoryLimit`](DecodeErrorKind::MemoryLimit) where a selector begins that takes too much, or
///   whose report does;
/// - [`OutOfMemory`](DecodeErrorKind::OutOfMemory) when the allocator has no memory for a part or
///   for the report.
pub fn decode<S: ReadSelector>(
  input: &[u8],
  context: &Context,
) -> Result<(S, UnknownPart), DecodeError> {
  decode_in(input, context, crate::alloc::global())
}

/// As [`decode`], taking the memory of any nested parts and of the report from `alloc`.
///
/// # Errors
///
/// As for [`decode`].
pub fn decode_in<S: ReadSelector<A>, A: Allocator + Clone>(
  input: &[u8],
  context: &Context,
  alloc: A,
) -> Result<(S, UnknownPart<A>), DecodeError> {
  let mut r = Reader::new(input);
  let mut unknown = UnknownPart::new_in(alloc.clone());
  // The only selector that lies on the stack.
  let mut sel = S::ALL;
  sel.read(&mut r, &mut unknown, &mut DecodeCx::new_in(context, alloc))?;
  if !r.is_empty() {
    return Err(invalid(r.offset()));
  }
  Ok((sel, unknown))
}

#[cold]
const fn invalid(at: usize) -> DecodeError {
  DecodeError::new(DecodeErrorKind::InvalidSelector, at)
}

/// Which byte of a row holds this bit.
#[inline]
const fn byte_of(bit: u64) -> usize {
  // A row of the input is no longer than a `usize` can say, and the places of a message are few.
  (bit / 7) as usize
}

/// The last bits of the two rows that a selector of a message begins with.
#[derive(Clone, Copy)]
struct LastBits {
  /// The last place that is named.
  place: u64,
  /// The rank among them of the last one that has a selector of its own.
  part: Option<u64>,
}

impl LastBits {
  /// How many bits stand in front of the places.
  #[inline]
  const fn flags(self) -> u64 {
    if self.part.is_some() { 2 } else { 1 }
  }

  /// How many bytes the two rows take.
  #[inline]
  const fn lens(self) -> (usize, usize) {
    let second = match self.part {
      Some(part) => byte_of(part) + 1,
      None => 0,
    };
    (byte_of(self.place + self.flags()) + 1, second)
  }
}

// ---- What the macro writes for a message, and the functions over it that do the work.

/// The selector of a message, as [`write_message`] sees it.
/// [`message_selector!`](crate::message_selector) writes it. Its set of places has `BYTES` bytes.
#[doc(hidden)]
pub trait Fields<const BYTES: usize>: WireSelector {
  /// The places of the fields that are wanted, the lowest first. Nobody asks for them where everything
  /// is.
  fn places(&self) -> impl Iterator<Item = u32>;

  /// Shows what is wanted of each field, in the order of the places.
  fn each<V: Visit>(&self, visit: &mut V) -> Result<(), V::Stop>;
}

/// The selector of a message, as [`read_message`] sees it, over `A`.
/// [`message_selector!`](crate::message_selector) writes it. Its set of places has `BYTES` bytes.
#[doc(hidden)]
pub trait ReadFields<const BYTES: usize, A: Allocator + Clone = Global>: ReadSelector<A> {
  /// Whether a field has this place.
  fn knows(place: u32) -> bool;

  /// Wants nothing any more. It clears one field after the other, so that no whole selector stands on
  /// the stack.
  fn clear(&mut self);

  /// Adds all of the field at this place. `false`: no field has it.
  fn insert_place(&mut self, place: u32) -> bool;

  /// Reads the own selector of the field at this place into what stands beside its bit. `false`: no
  /// field has the place, and nothing was read.
  fn read_part(
    &mut self,
    place: u32,
    r: &mut Reader<'_>,
    unknown: &mut UnknownPart<A>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<bool, DecodeError>;
}

/// Who is shown the fields of a selector.
#[doc(hidden)]
pub trait Visit {
  /// Why it wants to see no more.
  type Stop;

  /// What is wanted of the next field.
  fn field<S: WireSelector>(&mut self, want: Want<'_, S>) -> Result<(), Self::Stop>;
}

/// What of it has bytes: a part that says nothing has none.
#[inline]
fn spelled<S: WireSelector>(want: Want<'_, S>) -> Want<'_, S> {
  match want {
    Want::Part(part) if part.says_nothing() => Want::None,
    want => want,
  }
}

/// Whether the selector of a message is written as *nothing*.
#[doc(hidden)]
pub fn message_says_nothing<const BYTES: usize, S: Fields<BYTES>>(sel: &S) -> bool {
  struct Something;
  struct Look;

  impl Visit for Look {
    type Stop = Something;

    fn field<S: WireSelector>(&mut self, want: Want<'_, S>) -> Result<(), Something> {
      match spelled(want) {
        Want::None => Ok(()),
        Want::All | Want::Part(_) => Err(Something),
      }
    }
  }

  !sel.is_all() && sel.each(&mut Look).is_ok()
}

/// How many bytes [`write_message`] writes.
#[doc(hidden)]
pub fn message_len<const BYTES: usize, S: Fields<BYTES>>(sel: &S) -> usize {
  struct Measure<I> {
    places: I,
    named: u64,
    last: Option<LastBits>,
    /// What the own selectors of the fields take.
    parts: usize,
  }

  impl<I: Iterator<Item = u32>> Visit for Measure<I> {
    type Stop = Infallible;

    fn field<S: WireSelector>(&mut self, want: Want<'_, S>) -> Result<(), Infallible> {
      let place = match want {
        Want::None => None,
        Want::All | Want::Part(_) => self.places.next(),
      };
      let Some(place) = place.map(u64::from) else {
        return Ok(());
      };
      let mut part = self.last.and_then(|last| last.part);
      match spelled(want) {
        Want::None => return Ok(()),
        Want::All => {}
        Want::Part(own) => {
          part = Some(self.named);
          self.parts = self.parts.saturating_add(own.encoded_len());
        }
      }
      self.last = Some(LastBits { place, part });
      self.named += 1;
      Ok(())
    }
  }

  if sel.is_all() {
    return 1;
  }
  let mut measure = Measure {
    places: sel.places(),
    named: 0,
    last: None,
    parts: 0,
  };
  let Ok(()) = sel.each(&mut measure);
  let Some(last) = measure.last else {
    return 1;
  };
  let (first, second) = last.lens();
  (first + second).saturating_add(measure.parts)
}

/// Writes a row, given the bits that are set, the lowest first.
#[derive(Default)]
struct Row {
  byte: u8,
  /// How many bytes stand in front of that one.
  written: usize,
}

impl Row {
  fn set(&mut self, bit: u64, out: &mut Out<'_>) -> Result<(), EncodeError> {
    while self.written < byte_of(bit) {
      out.put(&[self.byte | 0x80])?;
      self.byte = 0;
      self.written += 1;
    }
    self.byte |= 1 << (bit % 7);
    Ok(())
  }

  fn end(self, out: &mut Out<'_>) -> Result<(), EncodeError> {
    out.put(&[self.byte])
  }
}

/// Writes the selector of a message.
#[doc(hidden)]
pub fn write_message<const BYTES: usize, S: Fields<BYTES>>(
  sel: &S,
  out: &mut Out<'_>,
) -> Result<(), EncodeError> {
  /// Looks for a field that has a selector of its own.
  struct AnyPart;
  struct Found;

  impl Visit for AnyPart {
    type Stop = Found;

    fn field<S: WireSelector>(&mut self, want: Want<'_, S>) -> Result<(), Found> {
      match spelled(want) {
        Want::None | Want::All => Ok(()),
        Want::Part(_) => Err(Found),
      }
    }
  }

  /// Writes the places behind the `flags`.
  struct Named<'o, 'b, I> {
    out: &'o mut Out<'b>,
    row: Row,
    flags: u64,
    places: I,
  }

  impl<I: Iterator<Item = u32>> Visit for Named<'_, '_, I> {
    type Stop = EncodeError;

    fn field<S: WireSelector>(&mut self, want: Want<'_, S>) -> Result<(), EncodeError> {
      let place = match want {
        Want::None => None,
        Want::All | Want::Part(_) => self.places.next(),
      };
      match (spelled(want), place) {
        (Want::None, _) | (_, None) => Ok(()),
        (_, Some(place)) => self.row.set(self.flags + u64::from(place), self.out),
      }
    }
  }

  /// Writes which of those fields have a selector of their own.
  struct Which<'o, 'b> {
    out: &'o mut Out<'b>,
    row: Row,
    rank: u64,
  }

  impl Visit for Which<'_, '_> {
    type Stop = EncodeError;

    fn field<S: WireSelector>(&mut self, want: Want<'_, S>) -> Result<(), EncodeError> {
      match spelled(want) {
        Want::None => return Ok(()),
        Want::All => {}
        Want::Part(_) => self.row.set(self.rank, self.out)?,
      }
      self.rank += 1;
      Ok(())
    }
  }

  /// Writes those selectors.
  struct Parts<'o, 'b>(&'o mut Out<'b>);

  impl Visit for Parts<'_, '_> {
    type Stop = EncodeError;

    fn field<S: WireSelector>(&mut self, want: Want<'_, S>) -> Result<(), EncodeError> {
      match spelled(want) {
        Want::None | Want::All => Ok(()),
        Want::Part(part) => part.write(self.0),
      }
    }
  }

  if sel.is_all() {
    return out.put(&[1]);
  }
  let parts = sel.each(&mut AnyPart).is_err();
  let mut row = Row::default();
  if parts {
    row.set(0, out)?;
  }
  let mut places = Named {
    out: &mut *out,
    row,
    flags: if parts { 2 } else { 1 },
    places: sel.places(),
  };
  sel.each(&mut places)?;
  let row = places.row;
  row.end(out)?;
  if !parts {
    return Ok(());
  }
  let mut which = Which {
    out: &mut *out,
    row: Row::default(),
    rank: 0,
  };
  sel.each(&mut which)?;
  let row = which.row;
  row.end(out)?;
  sel.each(&mut Parts(out))
}

/// Makes a selector everything. It stands apart, because it needs room for one on the stack.
#[inline(never)]
fn want_all<S: Selector>(sel: &mut S) {
  *sel = S::ALL;
}

/// Reads the selector of a message into `sel`, whatever that wanted before.
///
/// It calls itself for each level, so nothing here holds an `S`, not even for a moment.
#[doc(hidden)]
pub fn read_message<const BYTES: usize, S: ReadFields<BYTES, A>, A: Allocator + Clone>(
  sel: &mut S,
  r: &mut Reader<'_>,
  unknown: &mut UnknownPart<A>,
  cx: &mut DecodeCx<'_, Groto, A>,
) -> Result<(), DecodeError> {
  let at = r.offset();
  let named = match head(r)? {
    Head::Nothing => {
      sel.clear();
      return Ok(());
    }
    Head::Everything => {
      want_all(sel);
      return Ok(());
    }
    // A message has no types.
    Head::ByType(_) => return Err(invalid(at)),
    Head::Fields(named) => named,
  };

  sel.clear();
  let start = unknown.len();
  // The fields that are known, and in which something is not.
  let mut partly = Places::<BYTES>::NONE;
  let (mut last, mut reported) = (None::<LastBits>, 0_u64);
  for (rank, place) in (0_u64..).zip(named.places()) {
    let end = unknown.len();
    // No message has a field at a place that a `u32` cannot say.
    let known = u32::try_from(place).ok();
    if named.has_own(rank) {
      let read = match known {
        Some(known) if sel.read_part(known, r, unknown, cx)? => Some(known),
        _ => None,
      };
      match read {
        // All of it is known.
        Some(_) if unknown.len() == end => continue,
        Some(known) => partly = partly.with(known),
        None => {
          let before = r.clone();
          pass_over_own(r, cx)?;
          unknown.push(r.since(&before), before.offset(), cx)?;
        }
      }
      let part = Some(reported);
      last = Some(LastBits { place, part });
    } else {
      if known.is_some_and(|known| sel.insert_place(known)) {
        continue;
      }
      let part = last.and_then(|last| last.part);
      last = Some(LastBits { place, part });
    }
    reported += 1;
  }

  if let Some(last) = last {
    // Which places those were is asked again, so that no list of them is kept.
    let again = (0_u64..).zip(named.places()).filter_map(|(rank, place)| {
      let known = u32::try_from(place).ok().filter(|known| S::knows(*known));
      match known {
        Some(known) => partly.has(known).then_some((place, true)),
        None => Some((place, named.has_own(rank))),
      }
    });
    unknown.put_rows(start, last, again, at, cx)?;
  }
  Ok(())
}

// ---- What stands in the input.

/// A row of bits.
#[derive(Clone, Copy)]
struct Bits<'de>(&'de [u8]);

impl<'de> Bits<'de> {
  /// Each error is where the row begins.
  fn read(r: &mut Reader<'de>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let refused = |kind| Err(DecodeError::new(kind, at));
    let Some(last) = r.rest().iter().position(|byte| *byte < 0x80) else {
      return refused(DecodeErrorKind::UnexpectedEnd);
    };
    match r.take(last + 1)? {
      [_, .., 0] => refused(DecodeErrorKind::OverlongVarint),
      row => Ok(Self(row)),
    }
  }

  fn has(self, bit: u64) -> bool {
    let byte = usize::try_from(bit / 7).ok().and_then(|at| self.0.get(at));
    byte.is_some_and(|byte| (byte >> (bit % 7)) & 1 == 1)
  }

  /// The bits that are set, the lowest first.
  fn ones(self) -> impl Iterator<Item = u64> {
    (0_u64..).zip(self.0).flat_map(|(i, byte)| {
      (0_u64..7)
        .filter(move |bit| (*byte >> *bit) & 1 == 1)
        .map(move |bit| i * 7 + bit)
    })
  }

  /// How many bits are set.
  fn count(self) -> u64 {
    let ones = |byte: &u8| u64::from((byte & 0x7f).count_ones());
    self.0.iter().map(ones).sum()
  }

  /// The highest bit that is set. The last byte is zero only where there is none.
  fn last(self) -> Option<u64> {
    let (last, before) = self.0.split_last()?;
    let bit = last.checked_ilog2()?;
    Some(before.len() as u64 * 7 + u64::from(bit))
  }
}

/// The fields that a selector names.
#[derive(Clone, Copy)]
struct Named<'de> {
  x: Bits<'de>,
  /// How many bits of `x` stand in front of the places.
  flags: u64,
  /// Which of the fields have a selector of their own.
  own: Option<Bits<'de>>,
}

impl Named<'_> {
  /// The places, the lowest first.
  fn places(self) -> impl Iterator<Item = u64> {
    self
      .x
      .ones()
      .filter_map(move |bit| bit.checked_sub(self.flags))
  }

  /// Whether a selector of its own follows for the field of this rank among those that are named.
  fn has_own(self, rank: u64) -> bool {
    self.own.is_some_and(|own| own.has(rank))
  }
}

/// What a selector begins with.
enum Head<'de> {
  Nothing,
  Everything,
  Fields(Named<'de>),
  /// The number of the types is still to be read from it.
  ByType(Bits<'de>),
}

fn head<'de>(r: &mut Reader<'de>) -> Result<Head<'de>, DecodeError> {
  let x = Bits::read(r)?;
  Ok(match (x.0, x.has(0), x.has(1)) {
    ([0], ..) => Head::Nothing,
    ([1], ..) => Head::Everything,
    (_, false, _) => Head::Fields(Named {
      x,
      flags: 1,
      own: None,
    }),
    (_, true, false) => {
      let at = r.offset();
      let own = Bits::read(r)?;
      // One of the bits of `x` is no place.
      if own.last().is_none_or(|last| last >= x.count() - 1) {
        return Err(invalid(at));
      }
      Head::Fields(Named {
        x,
        flags: 2,
        own: Some(own),
      })
    }
    (_, true, true) => Head::ByType(x),
  })
}

/// How many types a selector names that begins with `x`, at `at`.
fn count_types(x: Bits<'_>, at: usize) -> Result<u32, DecodeError> {
  let overflow = DecodeError::new(DecodeErrorKind::IntegerOverflow, at);
  // Two bits and a `u32` have room in five bytes.
  if x.0.len() > 5 {
    return Err(overflow);
  }
  let bits = x
    .0
    .iter()
    .rev()
    .fold(0_u64, |bits, byte| (bits << 7) | u64::from(byte & 0x7f));
  match u32::try_from(bits >> 2) {
    Ok(0) => Err(invalid(at)),
    Ok(count) => Ok(count),
    Err(_) => Err(overflow),
  }
}

/// Where the own selector of a field begins. It is neither nothing nor everything.
fn begin_own(r: &Reader<'_>) -> Result<usize, DecodeError> {
  let at = r.offset();
  match r.rest() {
    [0 | 1, ..] => Err(invalid(at)),
    _ => Ok(at),
  }
}

/// Reads past the own selector of a field that this version does not have. It is held to every rule,
/// so that every reader refuses the same bytes.
fn pass_over_own<A>(
  r: &mut Reader<'_>,
  cx: &mut DecodeCx<'_, Groto, A>,
) -> Result<(), DecodeError> {
  let at = begin_own(r)?;
  cx.deeper::<(), _>(at, |cx| pass_over(r, false, cx))
}

/// `typed`: this one speaks of one type already.
fn pass_over<A>(
  r: &mut Reader<'_>,
  typed: bool,
  cx: &mut DecodeCx<'_, Groto, A>,
) -> Result<(), DecodeError> {
  let at = r.offset();
  let x = match head(r)? {
    Head::Nothing | Head::Everything => return Ok(()),
    Head::Fields(named) => {
      let own = named.own.map_or(0, Bits::count);
      return (0..own).try_for_each(|_| pass_over_own(r, cx));
    }
    Head::ByType(_) if typed => return Err(invalid(at)),
    Head::ByType(x) => x,
  };

  let count = count_types(x, at)?;
  let mut id = 0_u32;
  for _ in 0..count {
    let at = r.offset();
    let distance = r.varint32()?;
    if distance == 0 {
      return Err(invalid(at));
    }
    id = id
      .checked_add(distance)
      .ok_or(DecodeError::new(DecodeErrorKind::IntegerOverflow, at))?;
  }

  cx.deeper::<(), _>(r.offset(), |cx| {
    let before = r.clone();
    pass_over(r, true, cx)?;
    let others = r.since(&before);
    for _ in 0..count {
      let before = r.clone();
      pass_over(r, true, cx)?;
      // A type of which is wanted what is wanted of every other has no reason to be named.
      if matches!(others, [0] | [1]) && r.since(&before) == others {
        return Err(invalid(before.offset()));
      }
    }
    Ok(())
  })
}
