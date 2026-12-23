//! Numbers, and a view of a list of them.
//!
//! A packed list holds its numbers bare. They begin at an address that nothing aligns, so a list
//! cannot be borrowed as a slice. [`Numbers`] is the view that is borrowed in its place.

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
/// A codec under a marker of a fixed width needs a raw value of that width. A view of such a list
/// does not compile with another one.
pub trait Number: Copy + 'static {
  /// What it is made of.
  type Raw: Raw;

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
  u32: u32, |r| r;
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
