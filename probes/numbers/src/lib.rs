//! The view of a list of numbers: the fixed and the varint form, with or without nulls. It is safe
//! code but for one checked cast, and a wrong safe impl of `Number` gives `None`, never a wrong
//! read.
//!
//! A probe: nothing in it ships.
use core::num::NonZeroU32;

#[cfg(test)]
mod tests;

mod sealed {
  pub trait Sealed {}
}
/// The storage of a number: its little-endian bytes, or a varint. Sealed.
pub trait Raw: sealed::Sealed + Copy + 'static {
  const WIDTH: usize;
  fn read(bytes: &[u8]) -> Option<Self>;
  fn narrow(varint: u64) -> Option<Self>;
}
macro_rules! raw { ($($ty:ident),*) => {$(
  impl sealed::Sealed for $ty {}
  impl Raw for $ty {
    const WIDTH: usize = size_of::<$ty>();
    fn read(bytes: &[u8]) -> Option<Self> { bytes.try_into().ok().map($ty::from_le_bytes) }
    fn narrow(varint: u64) -> Option<Self> { $ty::try_from(varint).ok() }
  }
)*} }
raw!(u8, u16, u32, u64, u128);

/// A leaf that a packed list holds bare. Open: a newtype over a number may join.
pub trait Number: Copy + 'static {
  type Raw: Raw;
  fn from_raw(raw: Self::Raw) -> Option<Self>;
}
/// A number whose memory on a little-endian target is its wire form.
///
/// # Safety
/// `Self` has the size of `Self::Raw`, no padding, and every bit pattern is a value.
pub unsafe trait Plain: Number {}
macro_rules! number { ($($ty:ty: $raw:ty, |$r:ident| $e:expr;)*) => {$(
  impl Number for $ty {
    type Raw = $raw;
    fn from_raw($r: $raw) -> Option<Self> { $e }
  }
)*} }
number! {
  u32: u32, |r| Some(r);
  u64: u64, |r| Some(r);
  i32: u32, |r| Some(r as i32);
  i64: u64, |r| Some(r as i64);
  f32: u32, |r| Some(f32::from_bits(r));
  f64: u64, |r| Some(f64::from_bits(r));
  bool: u8, |r| match r { 0 => Some(false), 1 => Some(true), _ => None };
  NonZeroU32: u32, |r| NonZeroU32::new(r);
}
macro_rules! plain { ($($ty:ty),*) => {$(
  // SAFETY: a primitive of four or eight bytes, without padding; every bit pattern is a value.
  unsafe impl Plain for $ty {}
)*} }
plain!(u32, u64, i32, i64, f32, f64);

/// What a list of numbers holds: `T`, or `Option<T>` when an element may be null.
pub trait NumberItem: Sized {
  type Number: Number;
  /// `None` stands for a null. Where no element may be null, it makes no item.
  fn item(value: Option<Self::Number>) -> Option<Self>;
}
impl<T: Number> NumberItem for T {
  type Number = T;
  fn item(value: Option<T>) -> Option<T> {
    value
  }
}
impl<T: Number> NumberItem for Option<T> {
  type Number = T;
  fn item(value: Option<T>) -> Option<Option<T>> {
    Some(value)
  }
}
type RawOf<E> = <<E as NumberItem>::Number as Number>::Raw;

/// How the values of a packed list stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
  /// Each in the width of its type, little-endian.
  Fixed,
  /// Each as a varint, zigzag-coded first if the number is signed.
  Varint { zigzag: bool },
}

/// A borrowed list of numbers. `E` is `T`, or `Option<T>` when an element may be null.
///
/// How the numbers stand is a run-time fact, so a field has one borrowed type whatever arrives. A
/// packed list stays where it is, and nothing is allocated for it.
#[derive(Clone, Debug)]
pub struct Numbers<'a, E> {
  count: usize,
  form: Form<'a, E>,
}
#[derive(Clone, Debug)]
enum Form<'a, E> {
  /// One packed record: the values, with a zero for each null, and the bitmap if something is null.
  Packed {
    layout: Layout,
    validity: Option<&'a [u8]>,
    values: &'a [u8],
  },
  /// A stream, or packed records that a lenient policy added up.
  Collected(Vec<E>),
  /// A caller's own numbers, for an edit.
  Caller(&'a [E]),
}

impl<'a, E: NumberItem + Clone> Numbers<'a, E> {
  /// A decoder calls this after it has checked every rule of the layout.
  pub fn packed(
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
  /// Numbers that a decoder collected, such as those of a stream.
  pub fn collected(items: Vec<E>) -> Self {
    Self {
      count: items.len(),
      form: Form::Collected(items),
    }
  }
  /// So that an edit can put a caller's own numbers where the input's stood.
  pub const fn from_slice(items: &'a [E]) -> Self {
    Self {
      count: items.len(),
      form: Form::Caller(items),
    }
  }

  pub fn len(&self) -> usize {
    self.count
  }
  pub fn is_empty(&self) -> bool {
    self.count == 0
  }
  /// Whether `get` takes constant time. It walks where each number has a width of its own.
  pub fn is_indexed(&self) -> bool {
    !matches!(
      self.form,
      Form::Packed {
        layout: Layout::Varint { .. },
        ..
      }
    )
  }
  /// `None` past the end, and for a number that its type refuses.
  pub fn get(&self, i: usize) -> Option<E> {
    match &self.form {
      _ if i >= self.count => None,
      Form::Packed {
        layout: Layout::Fixed,
        validity,
        values,
      } => {
        let width = <RawOf<E> as Raw>::WIDTH;
        let at = i.checked_mul(width)?;
        let raw = <RawOf<E> as Raw>::read(values.get(at..at.checked_add(width)?)?);
        place::<E>(*validity, i, raw)
      }
      Form::Packed { .. } => self.slots().nth(i)?,
      Form::Collected(items) => items.get(i).cloned(),
      Form::Caller(items) => items.get(i).cloned(),
    }
  }
  /// One pass, in every form. A number that its type refuses is left out.
  pub fn iter(&self) -> NumbersIter<'_, E> {
    NumbersIter(self.slots())
  }
  fn slots(&self) -> Slots<'_, E> {
    let source = match &self.form {
      Form::Packed {
        layout,
        validity,
        values,
      } => Source::Packed {
        layout: *layout,
        validity: *validity,
        values: *values,
      },
      Form::Collected(items) => Source::Items(items),
      Form::Caller(items) => Source::Items(items),
    };
    Slots {
      at: 0,
      count: self.count,
      source,
    }
  }
  /// Adds one number, for a decoder that collects. A list that stands elsewhere is collected first.
  pub fn push(&mut self, item: E) {
    if !matches!(self.form, Form::Collected(_)) {
      self.form = Form::Collected(self.iter().collect());
    }
    if let Form::Collected(items) = &mut self.form {
      items.push(item);
      self.count = items.len();
    }
  }
  /// The layout, the bitmap and the values, for a codec that copies them. `None` when the list did
  /// not come packed.
  pub fn as_packed(&self) -> Option<(Layout, Option<&'a [u8]>, &'a [u8])> {
    match self.form {
      Form::Packed {
        layout,
        validity,
        values,
      } => Some((layout, validity, values)),
      Form::Collected(_) | Form::Caller(_) => None,
    }
  }
}
impl<'a, T: Plain> Numbers<'a, T> {
  /// The numbers as a slice: the caller's own, the collected ones, or the input's where its address
  /// is aligned and the target is little-endian.
  pub fn try_as_slice(&self) -> Option<&[T]> {
    match &self.form {
      Form::Packed {
        layout: Layout::Fixed,
        values,
        ..
      } => slice_of(values, self.count),
      Form::Packed { .. } => None,
      Form::Collected(items) => Some(items),
      Form::Caller(items) => Some(items),
    }
  }
  /// The same for `'a`: the input's own slice, or the caller's. `None` for collected numbers, which
  /// the view owns.
  pub fn try_as_input_slice(&self) -> Option<&'a [T]> {
    match self.form {
      Form::Packed {
        layout: Layout::Fixed,
        values,
        ..
      } => slice_of(values, self.count),
      Form::Caller(items) => Some(items),
      Form::Packed { .. } | Form::Collected(_) => None,
    }
  }
}
impl<'a, T: Plain> Numbers<'a, Option<T>> {
  /// Arrow's two parts: the bitmap, if something is null, and the values with a zero for each null.
  /// `None` when the list did not come packed.
  ///
  /// It asks for `Plain`, because a zero has to be a value: in a list of `NonZeroU32` it is none.
  pub fn parts(&self) -> Option<(Option<&'a [u8]>, Numbers<'a, T>)> {
    let (layout, validity, values) = self.as_packed()?;
    Some((validity, Numbers::packed(layout, self.count, None, values)))
  }
}

/// The numbers of a view, one after another.
#[derive(Clone, Debug)]
pub struct NumbersIter<'n, E>(Slots<'n, E>);
impl<E: NumberItem + Clone> Iterator for NumbersIter<'_, E> {
  type Item = E;
  fn next(&mut self) -> Option<E> {
    self.0.find_map(|slot| slot)
  }
  fn size_hint(&self) -> (usize, Option<usize>) {
    (0, Some(self.0.count - self.0.at))
  }
}

/// One item for each place in the list, so that a refused number moves no other one. The inner
/// `None` is such a number.
#[derive(Clone, Debug)]
struct Slots<'n, E> {
  at: usize,
  count: usize,
  source: Source<'n, E>,
}
#[derive(Clone, Debug)]
enum Source<'n, E> {
  /// `values` is what is left of them.
  Packed {
    layout: Layout,
    validity: Option<&'n [u8]>,
    values: &'n [u8],
  },
  Items(&'n [E]),
}
impl<E: NumberItem + Clone> Iterator for Slots<'_, E> {
  type Item = Option<E>;
  fn next(&mut self) -> Option<Option<E>> {
    let i = self.at;
    if i >= self.count {
      return None;
    }
    self.at += 1;
    Some(match &mut self.source {
      Source::Packed {
        layout: Layout::Fixed,
        validity,
        values,
      } => place::<E>(*validity, i, take_fixed::<RawOf<E>>(values)),
      Source::Packed {
        layout: Layout::Varint { zigzag },
        validity,
        values,
      } => place::<E>(*validity, i, take_varint::<RawOf<E>>(values, *zigzag)),
      Source::Items(items) => items.get(i).cloned(),
    })
  }
}

/// The item at one place: a null where the bitmap says so, and what the number's type makes of
/// `raw` everywhere else.
fn place<E: NumberItem>(validity: Option<&[u8]>, i: usize, raw: Option<RawOf<E>>) -> Option<E> {
  let null = validity.is_some_and(|b| b.get(i / 8).is_some_and(|x| x >> (i % 8) & 1 == 0));
  E::item(if null {
    None
  } else {
    Some(<E::Number as Number>::from_raw(raw?)?)
  })
}
fn take_fixed<R: Raw>(values: &mut &[u8]) -> Option<R> {
  let (one, rest) = values.split_at_checked(R::WIDTH)?;
  *values = rest;
  R::read(one)
}
fn take_varint<R: Raw>(values: &mut &[u8], zigzag: bool) -> Option<R> {
  let last = values.iter().position(|b| b & 0x80 == 0)?;
  let (one, rest) = values.split_at_checked(last + 1)?;
  *values = rest;
  let n = one
    .iter()
    .rev()
    .fold(0u64, |n, b| n << 7 | u64::from(b & 0x7f));
  R::narrow(if zigzag { unzigzag(n, R::WIDTH) } else { n })
}
/// The two's complement bits, in the width of the number, of a zigzag varint.
fn unzigzag(n: u64, width: usize) -> u64 {
  let v = (n >> 1) ^ (n & 1).wrapping_neg();
  if width >= 8 {
    v
  } else {
    v & ((1u64 << (8 * width)) - 1)
  }
}
/// The values as numbers in place. `None` where that would not be their memory.
fn slice_of<T: Plain>(values: &[u8], count: usize) -> Option<&[T]> {
  let at = values.as_ptr().cast::<T>();
  if cfg!(target_endian = "big")
    || !at.is_aligned()
    || Some(values.len()) != count.checked_mul(size_of::<T>())
  {
    return None;
  }
  // SAFETY: `at` is aligned, and `count * size_of::<T>()` is the length of `values`: both are
  // checked above. The result borrows what `values` borrows. The target is little-endian, and
  // `Plain` makes every bit pattern of these bytes a value.
  Some(unsafe { core::slice::from_raw_parts(at, count) })
}
