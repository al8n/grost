//! Numbers, and a view of a list of them.
//!
//! A packed list holds its numbers bare. They begin at an address that nothing aligns, so a list
//! cannot be borrowed as a slice. [`Numbers`] is the view that is borrowed in its place.

use core::{
  fmt::{self, Debug, Formatter},
  num::{
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroU8, NonZeroU16, NonZeroU32,
    NonZeroU64, NonZeroU128,
  },
};

#[cfg(not(any(feature = "std", feature = "alloc")))]
use core::marker::PhantomData;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::vec::Vec;

#[cfg(not(any(feature = "std", feature = "alloc")))]
use crate::groto::{NULL_ELEMENT, Reader, WireType};
use crate::{
  alloc::{Allocator, Global},
  error::WrongLength,
};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::{error::DecodeError, limits::Budget, shape::list::push};

mod sealed {
  /// How a number stands in the input: its little-endian bytes, or a varint.
  pub trait Raw: Copy + 'static {
    const WIDTH: usize;

    /// `None` unless there are exactly `WIDTH` bytes.
    fn read(bytes: &[u8]) -> Option<Self>;

    /// `None` when the number does not fit, and for a type that no varint holds.
    fn narrow(varint: u64) -> Option<Self>;
  }

  pub trait Plain {}
}

/// What a number is made of: `u8`, `u16`, `u32`, `u64` or `u128`, or 16 or 32 opaque bytes.
///
/// The trait is sealed.
pub trait Raw: sealed::Raw {}

impl<R: sealed::Raw> Raw for R {}

macro_rules! raw {
  ($($ty:ident),*) => {$(
    impl sealed::Raw for $ty {
      const WIDTH: usize = size_of::<$ty>();

      #[inline]
      fn read(bytes: &[u8]) -> Option<Self> {
        bytes.try_into().ok().map($ty::from_le_bytes)
      }

      #[inline]
      fn narrow(varint: u64) -> Option<Self> {
        $ty::try_from(varint).ok()
      }
    }
  )*};
}
raw!(u8, u16, u32, u64, u128);

macro_rules! raw_bytes {
  ($($width:literal),*) => {$(
    impl sealed::Raw for [u8; $width] {
      const WIDTH: usize = $width;

      #[inline]
      fn read(bytes: &[u8]) -> Option<Self> {
        bytes.try_into().ok()
      }

      #[inline]
      fn narrow(_: u64) -> Option<Self> {
        None
      }
    }
  )*};
}
raw_bytes!(16, 32);

/// A leaf that a packed list holds bare. A newtype over a number may join.
///
/// [`from_raw`](Self::from_raw) gives the same answer each time for the same raw value. An iterator
/// over a type that breaks this can be shorter than it says. It never reads wrongly.
///
/// All codecs of a number are for one scalar of the schema. A view copies the bytes of a list that
/// stands as the marker asks, and asks no codec again. So a type with codecs for two scalars would
/// write the bytes of the one under the name of the other.
///
/// A codec under a marker of a fixed width needs a raw value of that width. With another one, a view
/// can be neither read nor written under that marker: it does not compile. Without a heap, the view of
/// a stream of such elements shows none of them.
pub trait Number: Copy + 'static {
  /// What it is made of.
  type Raw: Raw;

  /// Whether every raw value is a number of this type, so that [`from_raw`](Self::from_raw) never
  /// answers `None`, and no codec of a fixed width refuses one.
  ///
  /// Then a view of a list in its fixed form is read without a look at the numbers. A wrong `true` is
  /// not unsafe: `from_raw` is asked again whenever a number is taken from the view. But a list that
  /// holds a value which the type refuses is then read without an error. There `get` answers `None`,
  /// the iterator is shorter than it says, and the bytes are sent on as they came.
  const EVERY_PATTERN: bool = false;

  /// `None` for a raw value that this type does not have, such as 2 for a `bool`.
  fn from_raw(raw: Self::Raw) -> Option<Self>;
}

/// A number of which every bit pattern is a value: the ten integers and the two floats.
///
/// The trait is sealed.
pub trait Plain: Number + sealed::Plain {}

macro_rules! plain {
  ($($ty:ty: $raw:ty, |$r:ident| $from:expr;)*) => {$(
    impl Number for $ty {
      type Raw = $raw;
      const EVERY_PATTERN: bool = true;

      #[inline]
      fn from_raw($r: $raw) -> Option<Self> {
        Some($from)
      }
    }
    impl sealed::Plain for $ty {}
    impl Plain for $ty {}
  )*};
}
plain! {
  u8: u8, |r| r;
  u16: u16, |r| r;
  u32: u32, |r| r;
  u64: u64, |r| r;
  u128: u128, |r| r;
  i8: u8, |r| r.cast_signed();
  i16: u16, |r| r.cast_signed();
  i32: u32, |r| r.cast_signed();
  i64: u64, |r| r.cast_signed();
  i128: u128, |r| r.cast_signed();
  f32: u32, |r| f32::from_bits(r);
  f64: u64, |r| f64::from_bits(r);
}

/// The numbers of which not every raw value is one.
macro_rules! picky {
  ($($ty:ty: $raw:ty, |$r:ident| $from:expr;)*) => {$(
    impl Number for $ty {
      type Raw = $raw;

      #[inline]
      fn from_raw($r: $raw) -> Option<Self> {
        $from
      }
    }
  )*};
}
picky! {
  bool: u8, |r| match r {
    0 => Some(false),
    1 => Some(true),
    _ => None,
  };
  char: u32, |r| char::from_u32(r);
  NonZeroU8: u8, |r| NonZeroU8::new(r);
  NonZeroU16: u16, |r| NonZeroU16::new(r);
  NonZeroU32: u32, |r| NonZeroU32::new(r);
  NonZeroU64: u64, |r| NonZeroU64::new(r);
  NonZeroU128: u128, |r| NonZeroU128::new(r);
  NonZeroI8: u8, |r| NonZeroI8::new(r.cast_signed());
  NonZeroI16: u16, |r| NonZeroI16::new(r.cast_signed());
  NonZeroI32: u32, |r| NonZeroI32::new(r.cast_signed());
  NonZeroI64: u64, |r| NonZeroI64::new(r.cast_signed());
  NonZeroI128: u128, |r| NonZeroI128::new(r.cast_signed());
}

// The opaque values. They are no `Plain` numbers: nothing reads them as an integer or a float.
macro_rules! opaque {
  ($($width:literal),*) => {$(
    impl Number for [u8; $width] {
      type Raw = [u8; $width];
      const EVERY_PATTERN: bool = true;

      #[inline]
      fn from_raw(raw: [u8; $width]) -> Option<Self> {
        Some(raw)
      }
    }
  )*};
}
opaque!(16, 32);

#[cfg(feature = "half_2")]
impl Number for half_2::f16 {
  type Raw = u16;
  const EVERY_PATTERN: bool = true;

  #[inline]
  fn from_raw(raw: u16) -> Option<Self> {
    Some(Self::from_bits(raw))
  }
}

#[cfg(feature = "uuid_1")]
impl Number for uuid_1::Uuid {
  type Raw = [u8; 16];
  const EVERY_PATTERN: bool = true;

  #[inline]
  fn from_raw(raw: [u8; 16]) -> Option<Self> {
    Some(Self::from_bytes(raw))
  }
}

/// The zigzag form of a signed number: 0, -1, 1 and -2 become 0, 1, 2 and 3.
#[inline]
pub(crate) const fn zigzag32(n: i32) -> u32 {
  ((n << 1) ^ (n >> 31)).cast_unsigned()
}

/// The way back from [`zigzag32`].
#[inline]
pub(crate) const fn unzigzag32(n: u32) -> i32 {
  (n >> 1).cast_signed() ^ -(n & 1).cast_signed()
}

/// As [`zigzag32`], in 64 bits.
#[inline]
pub(crate) const fn zigzag64(n: i64) -> u64 {
  ((n << 1) ^ (n >> 63)).cast_unsigned()
}

/// The way back from [`zigzag64`].
#[inline]
pub(crate) const fn unzigzag64(n: u64) -> i64 {
  (n >> 1).cast_signed() ^ -(n & 1).cast_signed()
}

/// What a list of numbers holds: `T`, or `Option<T>` when an element may be null.
pub trait NumberItem: Clone {
  /// The number, without its null.
  type Number: Number;

  /// The element for this value. `None` in is a null, and `None` out says that this type has none.
  fn item(value: Option<Self::Number>) -> Option<Self>;
}

impl<T: Number> NumberItem for T {
  type Number = T;

  #[inline]
  fn item(value: Option<T>) -> Option<T> {
    value
  }
}

impl<T: Number> NumberItem for Option<T> {
  type Number = T;

  #[inline]
  fn item(value: Option<T>) -> Option<Option<T>> {
    Some(value)
  }
}

/// How the values of a packed list stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layout {
  /// Each in the width of its type, little-endian.
  Fixed,
  /// Each as a varint, zigzag-coded first if the number is signed.
  Varint { zigzag: bool },
}

/// A borrowed list of numbers. For a packed one it allocates nothing.
///
/// `E` is `T`, or `Option<T>` when an element may be null. How the numbers stand is known at run time
/// alone, so a field has one borrowed type whatever arrives.
///
/// A list that came as one record for each element is collected in a vector, when there is a heap.
/// Without one the view keeps the stretch of the message that holds those records, and walks it: each
/// access reads the records in front of its element, those of other fields too. Such a list cannot be
/// added to a packed one.
#[derive(Clone)]
pub struct Numbers<'a, E, A: Allocator = Global> {
  count: usize,
  form: Form<'a, E, A>,
}

#[derive(Clone)]
enum Form<'a, E, A: Allocator = Global> {
  /// The values, with a zero for each null, and the bitmap if something is null.
  Packed {
    layout: Layout,
    validity: Option<&'a [u8]>,
    values: &'a [u8],
  },
  Slice(&'a [E]),
  /// Numbers that stand in no single stretch of the input, gathered here.
  #[cfg(any(feature = "std", feature = "alloc"))]
  Collected(Vec<E, A>),
  /// The records of a stream, and records of other fields between them. `element` is the identifier
  /// of one element.
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  Scattered {
    stretch: &'a [u8],
    element: u32,
    zigzag: bool,
    /// Without a heap nothing else here names the allocator.
    alloc: PhantomData<A>,
  },
}

/// The layout, the bitmap and the values of a packed list.
pub(crate) type Stands<'a> = (Layout, Option<&'a [u8]>, &'a [u8]);

/// The elements, and nothing of what stands between them.
impl<E: NumberItem + Debug, A: Allocator> Debug for Numbers<'_, E, A> {
  fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
    f.debug_list().entries(self.iter()).finish()
  }
}

type RawOf<E> = <<E as NumberItem>::Number as Number>::Raw;

/// It is given no allocator, so it names the default one. A view in another one is made by
/// [`from_slice_in`](Self::from_slice_in).
impl<'a, E: NumberItem> Numbers<'a, E> {
  /// A caller's own numbers.
  #[inline]
  pub const fn from_slice(items: &'a [E]) -> Self {
    Self {
      count: items.len(),
      form: Form::Slice(items),
    }
  }
}

impl<'a, E: NumberItem, A: Allocator> Numbers<'a, E, A> {
  /// A caller's own numbers, in a view over `alloc`. A view that lends takes no memory, so `alloc`
  /// only says which type it is.
  #[inline]
  pub fn from_slice_in(items: &'a [E], alloc: A) -> Self {
    drop(alloc);
    Self {
      count: items.len(),
      form: Form::Slice(items),
    }
  }

  /// A packed list. A decoder calls this when it has checked every rule of the layout.
  #[inline]
  pub(crate) const fn packed(
    layout: Layout,
    count: usize,
    validity: Option<&'a [u8]>,
    values: &'a [u8],
  ) -> Self {
    Self {
      count,
      form: Form::Packed {
        layout,
        validity,
        values,
      },
    }
  }

  /// A list whose first element came in a record of its own. `stretch` is that record.
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  #[inline]
  pub(crate) const fn scattered(stretch: &'a [u8], element: u32, zigzag: bool) -> Self {
    Self {
      count: 1,
      form: Form::Scattered {
        stretch,
        element,
        zigzag,
        alloc: PhantomData,
      },
    }
  }

  /// Takes one element more. `longer` gives the stretch that takes it in, where it is given the one that
  /// is there. `false`, and nothing is done, for a view that walks no records, and where there is no such
  /// stretch.
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  #[inline]
  pub(crate) fn lengthen(&mut self, longer: impl FnOnce(&'a [u8]) -> Option<&'a [u8]>) -> bool {
    let Form::Scattered { stretch, .. } = &mut self.form else {
      return false;
    };
    let Some(longer) = longer(stretch) else {
      return false;
    };
    *stretch = longer;
    self.count += 1;
    true
  }

  /// A list that has no element yet, and will hold its own.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  pub(crate) fn collected_in(alloc: A) -> Self {
    Self {
      count: 0,
      form: Form::Collected(Vec::new_in(alloc)),
    }
  }

  /// Adds `more` behind the numbers that are there, all in one vector. The room is taken from the
  /// `budget` before it is made. A view that does not hold its numbers in a vector has paid for
  /// none of them, and gets one with room for them and for the new ones, from the allocator of the
  /// `budget`.
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub(crate) fn add(
    &mut self,
    more: impl ExactSizeIterator<Item = E>,
    budget: &mut Budget<A>,
    at: usize,
  ) -> Result<(), DecodeError>
  where
    A: Clone,
  {
    if let Form::Collected(items) = &mut self.form {
      budget.make_room(items, more.len(), at)?;
      more
        .into_iter()
        .try_for_each(|item| push(items, item, at))?;
      self.count = items.len();
      return Ok(());
    }
    let mut items = budget.list();
    budget.make_room(&mut items, self.count.saturating_add(more.len()), at)?;
    self
      .iter()
      .chain(more)
      .try_for_each(|item| push(&mut items, item, at))?;
    self.count = items.len();
    self.form = Form::Collected(items);
    Ok(())
  }

  /// How many bytes a number takes in [`Layout::Fixed`].
  pub(crate) const WIDTH: usize = <RawOf<E> as sealed::Raw>::WIDTH;

  /// How a packed list stands, for a codec that copies it.
  #[inline]
  pub(crate) const fn as_packed(&self) -> Option<Stands<'a>> {
    match self.form {
      Form::Packed {
        layout,
        validity,
        values,
      } => Some((layout, validity, values)),
      _ => None,
    }
  }

  /// How many numbers there are, the nulls included.
  #[inline]
  pub const fn len(&self) -> usize {
    self.count
  }

  /// Whether there are none.
  #[inline]
  pub const fn is_empty(&self) -> bool {
    self.count == 0
  }

  /// Whether [`get`](Self::get) takes constant time. Where each number has a width of its own, and
  /// where the view walks the records of a stream, it walks: then use [`iter`](Self::iter).
  #[inline]
  pub const fn is_indexed(&self) -> bool {
    match self.form {
      Form::Packed {
        layout: Layout::Varint { .. },
        ..
      } => false,
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      Form::Scattered { .. } => false,
      _ => true,
    }
  }

  /// The element at place `i`. `None` past the end.
  pub fn get(&self, i: usize) -> Option<E> {
    if i >= self.count {
      return None;
    }
    match self.form {
      Form::Packed {
        layout: Layout::Fixed,
        validity,
        values,
      } => {
        let start = i.checked_mul(Self::WIDTH)?;
        let bytes = values.get(start..start.checked_add(Self::WIDTH)?)?;
        item::<E>(validity, i, sealed::Raw::read(bytes))
      }
      Form::Packed { .. } => self.slots().nth(i)?,
      Form::Slice(items) => items.get(i).cloned(),
      #[cfg(any(feature = "std", feature = "alloc"))]
      Form::Collected(ref items) => items.get(i).cloned(),
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      Form::Scattered { .. } => self.slots().nth(i)?,
    }
  }

  /// All elements, in one pass.
  #[inline]
  pub fn iter(&self) -> NumbersIter<'_, E> {
    NumbersIter(self.slots())
  }

  /// The form as an iterator walks it. A vector is lent, and not copied, so an iterator needs no
  /// allocator, and names the default one.
  #[inline]
  fn lent(&self) -> Form<'_, E> {
    match self.form {
      Form::Packed {
        layout,
        validity,
        values,
      } => Form::Packed {
        layout,
        validity,
        values,
      },
      Form::Slice(items) => Form::Slice(items),
      #[cfg(any(feature = "std", feature = "alloc"))]
      Form::Collected(ref items) => Form::Slice(items),
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      Form::Scattered {
        stretch,
        element,
        zigzag,
        ..
      } => Form::Scattered {
        stretch,
        element,
        zigzag,
        alloc: PhantomData,
      },
    }
  }

  fn slots(&self) -> Slots<'_, E> {
    Slots {
      at: 0,
      count: self.count,
      rest: self.lent(),
    }
  }

  /// Copies all elements to `out`.
  ///
  /// # Errors
  ///
  /// [`WrongLength`] when `out` has another length than the list. Then nothing is copied.
  pub fn copy_to_slice(&self, out: &mut [E]) -> Result<(), WrongLength> {
    if out.len() != self.count {
      return Err(WrongLength::new(self.count, out.len()));
    }
    if let Form::Slice(items) = self.form {
      out.clone_from_slice(items);
      return Ok(());
    }
    for (slot, item) in out.iter_mut().zip(self.iter()) {
      *slot = item;
    }
    Ok(())
  }

  /// All elements, in a vector of their own, which takes its memory from the default allocator.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  pub fn to_vec(&self) -> std::vec::Vec<E> {
    match &self.form {
      Form::Slice(items) => items.to_vec(),
      Form::Collected(items) => items.to_vec(),
      Form::Packed { .. } => self.iter().collect(),
    }
  }
}

impl<'a, T: Plain, A: Allocator> Numbers<'a, Option<T>, A> {
  /// The bitmap, if something is null, and the values with a zero for each null. `None` for every
  /// view that is not over one packed list, such as that of a caller's own numbers.
  ///
  /// Bit `i % 8` of byte `i / 8` of the bitmap is 1 when element `i` is there. The function asks for
  /// [`Plain`], because the zero of a null has to be a value: in a list of `NonZeroU32` it is none.
  #[allow(
    clippy::type_complexity,
    reason = "a name for the pair would hide what the two are"
  )]
  pub const fn parts(&self) -> Option<(Option<&'a [u8]>, Numbers<'a, T, A>)> {
    match self.as_packed() {
      Some((layout, validity, values)) => {
        Some((validity, Numbers::packed(layout, self.count, None, values)))
      }
      None => None,
    }
  }
}

/// The elements of [`Numbers`], one after another.
#[derive(Clone)]
pub struct NumbersIter<'n, E>(Slots<'n, E>);

/// The elements that are left.
impl<E: NumberItem + Debug> Debug for NumbersIter<'_, E> {
  fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
    f.debug_list().entries(self.clone()).finish()
  }
}

impl<E: NumberItem> Iterator for NumbersIter<'_, E> {
  type Item = E;

  /// A number that its type refuses now, though it took it when the list was read, is left out.
  #[inline]
  fn next(&mut self) -> Option<E> {
    self.0.find_map(|item| item)
  }

  #[inline]
  fn size_hint(&self) -> (usize, Option<usize>) {
    let left = self.0.count - self.0.at;
    (left, Some(left))
  }
}

impl<E: NumberItem> ExactSizeIterator for NumbersIter<'_, E> {}

impl<E: NumberItem> core::iter::FusedIterator for NumbersIter<'_, E> {}

/// One item for each place in the list, so that a number that is refused moves no other one. The
/// inner `None` is such a number.
#[derive(Clone)]
struct Slots<'n, E> {
  at: usize,
  count: usize,
  /// Its `values` are what is left of them.
  rest: Form<'n, E>,
}

impl<E: NumberItem> Iterator for Slots<'_, E> {
  type Item = Option<E>;

  #[inline]
  fn next(&mut self) -> Option<Option<E>> {
    let i = self.at;
    if i >= self.count {
      return None;
    }
    self.at += 1;
    Some(match &mut self.rest {
      Form::Packed {
        layout,
        validity,
        values,
      } => {
        let raw = match layout {
          Layout::Fixed => take_fixed::<RawOf<E>>(values),
          Layout::Varint { zigzag } => take_varint::<RawOf<E>>(values, *zigzag),
        };
        item::<E>(*validity, i, raw)
      }
      Form::Slice(items) => items.get(i).cloned(),
      // `slots` lends the vector as a slice.
      #[cfg(any(feature = "std", feature = "alloc"))]
      Form::Collected(items) => items.get(i).cloned(),
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      Form::Scattered {
        stretch,
        element,
        zigzag,
        ..
      } => take_record::<E>(stretch, *element, *zigzag),
    })
  }
}

/// The element at one place: a null where the bitmap says so, and what the number's type makes of
/// `raw` everywhere else.
#[inline]
fn item<E: NumberItem>(validity: Option<&[u8]>, i: usize, raw: Option<RawOf<E>>) -> Option<E> {
  let present = |bits: &[u8]| {
    bits
      .get(i / 8)
      .is_some_and(|byte| (byte >> (i % 8)) & 1 == 1)
  };
  if validity.is_none_or(present) {
    E::item(Some(E::Number::from_raw(raw?)?))
  } else {
    E::item(None)
  }
}

#[inline]
fn take_fixed<R: sealed::Raw>(values: &mut &[u8]) -> Option<R> {
  let (one, rest) = values.split_at_checked(R::WIDTH)?;
  *values = rest;
  R::read(one)
}

#[inline]
fn take_varint<R: sealed::Raw>(values: &mut &[u8], zigzag: bool) -> Option<R> {
  let last = values.iter().position(|byte| byte & 0x80 == 0)?;
  let (one, rest) = values.split_at_checked(last + 1)?;
  *values = rest;
  let n = one
    .iter()
    .rev()
    .fold(0_u64, |n, byte| (n << 7) | u64::from(byte & 0x7f));
  R::narrow(if zigzag { unzigzag(n, R::WIDTH) } else { n })
}

/// Reads on to the next element of a stream, a null one too, and passes over everything else.
///
/// The records were checked when the message was read, so no read fails here.
#[cfg(not(any(feature = "std", feature = "alloc")))]
fn take_record<E: NumberItem>(stretch: &mut &[u8], element: u32, zigzag: bool) -> Option<E> {
  let mut r = Reader::new(stretch);
  let found = loop {
    let key = r.key().ok()??;
    if key.identifier() == element {
      break item::<E>(None, 0, take_value::<RawOf<E>>(&mut r, element, zigzag));
    }
    // The identifier of a null element has the same tag, and all three bits of its wire type.
    if key.identifier() == element | WireType::Extended as u32 && key.code() == NULL_ELEMENT {
      r.skip(key).ok()?;
      break E::item(None);
    }
    r.skip(key).ok()?;
  };
  *stretch = r.rest();
  found
}

/// The value of one element of a stream, behind its identifier. `None` where the raw value has another
/// width than the encoding: a stream has no marker by which a mistake in an impl would not compile.
#[cfg(not(any(feature = "std", feature = "alloc")))]
fn take_value<R: sealed::Raw>(r: &mut Reader<'_>, element: u32, zigzag: bool) -> Option<R> {
  let width = match WireType::of(element) {
    WireType::Varint => {
      let n = r.varint64().ok()?;
      return R::narrow(if zigzag { unzigzag(n, R::WIDTH) } else { n });
    }
    WireType::Fixed32 => 4,
    WireType::Fixed64 => 8,
    WireType::Fixed128 => 16,
    WireType::Fixed256 => 32,
    WireType::LengthDelimited | WireType::Packed | WireType::Extended => return None,
  };
  R::read(r.take(width).ok()?)
}

/// The two's complement bits, in `width` bytes, of a zigzag-coded number.
#[inline]
const fn unzigzag(n: u64, width: usize) -> u64 {
  let n = (n >> 1) ^ (n & 1).wrapping_neg();
  if width >= 8 {
    n
  } else {
    n & ((1 << (8 * width)) - 1)
  }
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
