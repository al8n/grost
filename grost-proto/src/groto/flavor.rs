use core::borrow::Borrow;

use super::{Out, Reader, WireType, map};
use crate::{
  alloc::Allocator,
  codec::{Elements, Encode, Entries, ItemWriter},
  context::{Common, DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, EncodeError},
  flavor::Flavor,
  marker::Wire,
  numbers::{NumberItem, Numbers},
};

/// The binary flavor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Groto;

/// The settings of groto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Context {
  common: Common,
}

impl Context {
  /// What every flavor has.
  #[inline]
  pub const fn common(&self) -> Common {
    self.common
  }

  /// Sets what every flavor has.
  #[inline]
  #[must_use]
  pub const fn with_common(mut self, common: Common) -> Self {
    self.common = common;
    self
  }
}

impl AsRef<Common> for Context {
  #[inline]
  fn as_ref(&self) -> &Common {
    &self.common
  }
}

/// One record of a container field, and where it stands in its message.
///
/// Whoever collects the elements needs none of it. A view that keeps the records asks where they stand.
#[derive(Debug, Clone, Copy)]
pub struct Record<'de> {
  /// The message, up to the end of this record.
  message: &'de [u8],
  /// Where this record begins in it.
  begins: usize,
  element: u32,
  /// Whether a varint element is zigzag-coded.
  #[cfg_attr(
    any(feature = "std", feature = "alloc"),
    allow(dead_code, reason = "only a view that walks the records asks")
  )]
  zigzag: bool,
}

impl<'de> Record<'de> {
  /// `message` ends behind this record, which begins at `begins` in it, in front of its identifier.
  #[inline]
  pub(super) const fn new(message: &'de [u8], begins: usize, element: u32, zigzag: bool) -> Self {
    Self {
      message,
      begins,
      element,
      zigzag,
    }
  }

  /// This record alone, its identifier included.
  #[inline]
  pub fn stretch(&self) -> &'de [u8] {
    self.message.get(self.begins..).unwrap_or(&[])
  }

  /// The message from where `part` begins to the end of this record. Records of other fields can stand
  /// there too. `None` where `part` is none of this message's, as when an earlier body of the same message
  /// gave it.
  ///
  /// So a container that keeps where its records stand gives the stretch that it has, and gets the one
  /// that takes in this record.
  pub fn since(&self, part: &[u8]) -> Option<&'de [u8]> {
    let begins = part
      .as_ptr()
      .addr()
      .checked_sub(self.message.as_ptr().addr())?;
    let end = begins.checked_add(part.len())?;
    if end > self.message.len() {
      return None;
    }
    self.message.get(begins..)
  }

  /// The identifier of one element: `tag × 8 + wire type`.
  #[inline]
  pub const fn element(&self) -> u32 {
    self.element
  }

  #[cfg(not(any(feature = "std", feature = "alloc")))]
  #[inline]
  pub(super) const fn zigzag(&self) -> bool {
    self.zigzag
  }
}

/// How many bytes the varint of `n` takes.
#[inline]
pub(super) fn varint_len(n: impl Into<u64>) -> usize {
  varing::encoded_u64_varint_len(n.into()).get()
}

/// How many bytes `length` bytes take behind their length.
#[inline]
pub(super) fn delimited_len(length: usize) -> usize {
  varint_len(length as u64).saturating_add(length)
}

impl SizeCx<'_, Groto> {
  /// What `content` adds up, and the length in front of it.
  ///
  /// [`WriteCx::delimited`] is its other half: a container calls each of them once for itself.
  pub fn delimited(&mut self, content: impl FnOnce(&mut Self) -> usize) -> usize {
    delimited_len(self.measure(content))
  }
}

impl WriteCx<'_, Groto> {
  /// Writes a length, a varint of 32 bits, and then `content`.
  ///
  /// # Errors
  ///
  /// Those of `content` and of the writer, [`SizeMismatch`](EncodeError::SizeMismatch) when `content`
  /// writes another number of bytes than the first pass measured, and
  /// [`TooLong`](EncodeError::TooLong) when there was no first pass, and the length needs more than
  /// 32 bits.
  pub fn delimited(
    &mut self,
    out: &mut Out<'_>,
    content: impl FnOnce(&mut Out<'_>, &mut Self) -> Result<(), EncodeError>,
  ) -> Result<(), EncodeError> {
    let Some(length) = self.next_length()? else {
      let start = out.mark();
      content(out, self)?;
      return out.put_len_before(start);
    };
    out.varint32(length)?;
    let start = out.mark();
    content(out, self)?;
    // `content` can have put another writer in the place of this one, which stands before `start`.
    match out.mark().checked_sub(start) {
      Some(written) if written as u64 == u64::from(length) => Ok(()),
      _ => Err(EncodeError::SizeMismatch),
    }
  }
}

impl Flavor for Groto {
  type WireType = WireType;
  type Context = Context;
  type Reader<'de> = Reader<'de>;
  type Writer<'b> = Out<'b>;
  type NumberList<'a, E: NumberItem + 'a, A: Allocator> = Numbers<'a, E, A>;
  type Record<'de> = Record<'de>;

  const NAME: &'static str = "groto";
  const LIST: WireType = WireType::Packed;
  const MAP: WireType = WireType::Packed;

  #[inline]
  fn reader(input: &[u8]) -> Reader<'_> {
    Reader::new(input)
  }

  #[inline]
  fn offset(r: &Reader<'_>) -> usize {
    r.offset()
  }

  #[inline]
  fn null_len<M: Wire<Self>>() -> usize {
    M::FIXED.unwrap_or(1)
  }

  #[inline]
  fn write_null<M: Wire<Self>>(out: &mut Out<'_>) -> Result<(), EncodeError> {
    out.put_with(Self::null_len::<M>(), |_| {})
  }

  #[inline]
  fn list_len<'e, M, E, W, I>(items: I, how: &W, cx: &mut SizeCx<'_, Self>) -> usize
  where
    M: Wire<Self>,
    E: ?Sized + 'e,
    W: ItemWriter<Self, M, E>,
    I: Iterator<Item = &'e E> + Clone,
  {
    size_items::<M, E, W, I>(items, how, cx)
  }

  #[inline]
  fn write_list<'e, M, E, W, I>(
    items: I,
    how: &W,
    out: &mut Out<'_>,
    cx: &mut WriteCx<'_, Self>,
  ) -> Result<(), EncodeError>
  where
    M: Wire<Self>,
    E: ?Sized + 'e,
    W: ItemWriter<Self, M, E>,
    I: Iterator<Item = &'e E> + Clone,
  {
    write_items::<M, E, W, I>(items, how, out, cx)
  }

  #[inline]
  fn read_list<'de, M, S, A>(
    r: &mut Reader<'de>,
    sink: &mut S,
    cx: &mut DecodeCx<'_, Self, A>,
  ) -> Result<(), DecodeError>
  where
    M: Wire<Self>,
    S: Elements<'de, Self, A>,
  {
    Packed::open::<M>(r)?.read::<M, S, A>(sink, cx)
  }

  #[inline]
  fn map_len<'e, KM, VM, K, V, W, I>(entries: I, how: &W, cx: &mut SizeCx<'_, Self>) -> usize
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    K: Encode<Self, KM> + 'e,
    V: 'e,
    W: ItemWriter<Self, VM, V>,
    I: Iterator<Item = (&'e K, &'e V)> + Clone,
  {
    map::size::<KM, VM, K, V, W, I>(entries, how, cx)
  }

  #[inline]
  fn write_map<'e, KM, VM, K, V, W, I>(
    entries: I,
    how: &W,
    out: &mut Out<'_>,
    cx: &mut WriteCx<'_, Self>,
  ) -> Result<(), EncodeError>
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    K: Encode<Self, KM> + 'e,
    V: 'e,
    W: ItemWriter<Self, VM, V>,
    I: Iterator<Item = (&'e K, &'e V)> + Clone,
  {
    map::write::<KM, VM, K, V, W, I>(entries, how, out, cx)
  }

  #[inline]
  fn read_map<'de, KM, VM, S, A>(
    r: &mut Reader<'de>,
    sink: &mut S,
    cx: &mut DecodeCx<'_, Self, A>,
  ) -> Result<(), DecodeError>
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    S: Entries<'de, Self, A>,
  {
    map::read::<KM, VM, S, A>(r, sink, cx)
  }
}

/// The number in front of the elements. Where an element may be null, its lowest bit says whether one
/// is, and so whether a bitmap follows.
#[inline]
pub(super) const fn header(count: u64, nullable: bool, nulls: bool) -> u64 {
  if nullable {
    (count << 1) | nulls as u64
  } else {
    count
  }
}

/// How many bytes a packed list takes. The items are elements, or references to them.
pub(super) fn size_items<M, E, W, I>(items: I, how: &W, cx: &mut SizeCx<'_, Groto>) -> usize
where
  M: Wire<Groto>,
  E: ?Sized,
  W: ItemWriter<Groto, M, E>,
  I: Iterator<Item: Borrow<E>>,
{
  cx.delimited(|cx| {
    if let Some(width) = M::FIXED
      && !M::NULLABLE
    {
      let count = items.count();
      return varint_len(count as u64).saturating_add(count.saturating_mul(width));
    }
    let (mut count, mut nulls, mut values) = (0_usize, false, 0_usize);
    for item in items {
      let item: &E = item.borrow();
      count += 1;
      nulls |= M::NULLABLE && !how.present(item);
      values = values.saturating_add(how.len(item, cx));
    }
    let bitmap = if nulls { count.div_ceil(8) } else { 0 };
    varint_len(header(count as u64, M::NULLABLE, nulls))
      .saturating_add(bitmap)
      .saturating_add(values)
  })
}

/// Writes a packed list. The items are elements, or references to them.
///
/// It walks them up to three times, and nobody vouches that they are the same each time. So the count
/// is compared at the end, and the bitmap is written without trust in it.
pub(super) fn write_items<M, E, W, I>(
  items: I,
  how: &W,
  out: &mut Out<'_>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  M: Wire<Groto>,
  E: ?Sized,
  W: ItemWriter<Groto, M, E>,
  I: Iterator<Item: Borrow<E>> + Clone,
{
  cx.delimited(out, |out, cx| {
    let (count, nulls) = if M::NULLABLE {
      items
        .clone()
        .fold((0_usize, false), |(count, nulls), item| {
          (count + 1, nulls | !how.present(item.borrow()))
        })
    } else {
      (items.clone().count(), false)
    };
    let stated = u32::try_from(count).map_err(|_| EncodeError::TooLong)?;
    out.varint64(header(stated.into(), M::NULLABLE, nulls))?;
    if nulls {
      let present = items.clone().map(|item| how.present(item.borrow()));
      put_bitmap(out, count, present)?;
    }
    let mut written = 0_usize;
    for item in items {
      how.write(item.borrow(), out, cx)?;
      written += 1;
    }
    if written == count {
      Ok(())
    } else {
      Err(EncodeError::SizeMismatch)
    }
  })
}

/// Writes a bitmap of `count` bits. `present` can be longer or shorter than that: somebody who gives
/// other elements each time is found out behind the elements.
pub(super) fn put_bitmap(
  out: &mut Out<'_>,
  count: usize,
  present: impl Iterator<Item = bool>,
) -> Result<(), EncodeError> {
  out.put_with(count.div_ceil(8), |bits| {
    for (i, present) in present.enumerate() {
      if present && let Some(byte) = bits.get_mut(i / 8) {
        *byte |= 1 << (i % 8);
      }
    }
  })
}

/// What stands in front of the elements of a container, or of the keys of a map.
pub(super) struct Header {
  pub(super) count: usize,
  /// Whether an element is null, and so whether there is a bitmap.
  pub(super) nulls: bool,
  /// Where it stands.
  pub(super) at: usize,
}

impl Header {
  /// `M` is the marker of what can be null: of an element, or of a map's value.
  pub(super) fn read<M: Wire<Groto>>(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let refused = |kind| DecodeError::new(kind, at);
    let (count, nulls) = if M::NULLABLE {
      let header = r.varint64()?;
      let count =
        u32::try_from(header >> 1).map_err(|_| refused(DecodeErrorKind::IntegerOverflow))?;
      (count, header & 1 == 1)
    } else {
      (r.varint32()?, false)
    };
    if nulls && count == 0 {
      return Err(refused(DecodeErrorKind::NullsInEmptyContainer));
    }
    // Where a `usize` cannot hold the count, no input is that long either.
    let count = usize::try_from(count).map_err(|_| refused(DecodeErrorKind::LengthMismatch))?;
    Ok(Self { count, nulls, at })
  }

  /// The bitmap, if there is one.
  pub(super) fn bitmap<'de>(&self, r: &mut Reader<'de>) -> Result<Option<&'de [u8]>, DecodeError> {
    self.nulls.then(|| bitmap(r, self.count)).transpose()
  }

  /// The count does not fit the bytes behind it.
  #[inline]
  pub(super) const fn mismatch(&self) -> DecodeError {
    DecodeError::new(DecodeErrorKind::LengthMismatch, self.at)
  }
}

/// A packed list whose header and bitmap are checked, and whose count fits its bytes.
#[derive(Clone)]
pub(super) struct Packed<'de> {
  pub(super) count: usize,
  /// Where the header stands.
  at: usize,
  /// There only when an element is null. The bit of an element that is there is 1.
  pub(super) validity: Option<&'de [u8]>,
  /// The elements, and nothing behind them.
  pub(super) values: Reader<'de>,
}

impl<'de> Packed<'de> {
  /// Reads everything in front of the elements, and passes over the whole list.
  pub(super) fn open<M: Wire<Groto>>(r: &mut Reader<'de>) -> Result<Self, DecodeError> {
    let mut values = r.delimited()?;
    let header = Header::read::<M>(&mut values)?;
    let validity = header.bitmap(&mut values)?;
    let count = header.count;
    let left = values.rest().len();
    let fits = match M::FIXED {
      Some(width) => count.checked_mul(width) == Some(left),
      None => count
        .checked_mul(M::MIN_LEN)
        .is_some_and(|least| least <= left),
    };
    if !fits {
      return Err(header.mismatch());
    }
    Ok(Self {
      count,
      at: header.at,
      validity,
      values,
    })
  }

  /// Gives each element to `sink`.
  pub(super) fn read<M, S, A>(
    self,
    sink: &mut S,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<(), DecodeError>
  where
    M: Wire<Groto>,
    S: Elements<'de, Groto, A>,
  {
    let Self {
      count,
      at,
      validity,
      mut values,
    } = self;
    sink.begin(Some(count), at, cx)?;
    for i in 0..count {
      if validity.is_none_or(|bits| is_set(bits, i)) {
        sink.value(&mut values, cx)?;
        continue;
      }
      sink.null(null_slot::<M>(&mut values)?, cx)?;
    }
    nothing_left(&values)
  }

  /// Checks the slot of each null, and tells `f` where it begins. It passes over the other elements,
  /// and so `M` has a fixed width.
  pub(super) fn each_null<M: Wire<Groto>>(
    &self,
    mut f: impl FnMut(usize) -> Result<(), DecodeError>,
  ) -> Result<(), DecodeError> {
    let width = Groto::null_len::<M>();
    for (byte, bits) in self.validity.unwrap_or(&[]).iter().enumerate() {
      let mut nulls = !bits;
      while nulls != 0 {
        let i = byte * 8 + nulls.trailing_zeros() as usize;
        if i >= self.count {
          return Ok(());
        }
        nulls &= nulls - 1;
        let mut slot = self.values.clone();
        slot.take(i * width)?;
        f(null_slot::<M>(&mut slot)?)?;
      }
    }
    Ok(())
  }
}

/// Refuses what is left behind the last element.
#[inline]
pub(super) fn nothing_left(r: &Reader<'_>) -> Result<(), DecodeError> {
  if r.is_empty() {
    Ok(())
  } else {
    Err(DecodeError::new(
      DecodeErrorKind::LengthMismatch,
      r.offset(),
    ))
  }
}

/// Passes over the slot of a null, and says where it begins.
#[inline]
pub(super) fn null_slot<M: Wire<Groto>>(values: &mut Reader<'_>) -> Result<usize, DecodeError> {
  let at = values.offset();
  let zeros = values.take(Groto::null_len::<M>())?;
  if zeros.iter().any(|byte| *byte != 0) {
    return Err(DecodeError::new(DecodeErrorKind::NonZeroNullSlot, at));
  }
  Ok(at)
}

#[inline]
pub(super) fn is_set(bits: &[u8], i: usize) -> bool {
  bits
    .get(i / 8)
    .is_some_and(|byte| (byte >> (i % 8)) & 1 == 1)
}

/// The bitmap of `count` elements, of which there is one at least.
fn bitmap<'de>(r: &mut Reader<'de>, count: usize) -> Result<&'de [u8], DecodeError> {
  let at = r.offset();
  let bits = r.take(count.div_ceil(8))?;
  let used = count % 8;
  if used != 0 && bits.last().is_some_and(|last| last >> used != 0) {
    return Err(DecodeError::new(DecodeErrorKind::NonZeroBitmapPadding, at));
  }
  let present: usize = bits.iter().map(|byte| byte.count_ones() as usize).sum();
  if present == count {
    return Err(DecodeError::new(DecodeErrorKind::NoNullInBitmap, at));
  }
  Ok(bits)
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
