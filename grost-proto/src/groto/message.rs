//! A message: its records, and the functions that write one and read one.
//!
//! A message is written in two passes. The first says how long it is, and the second writes into
//! memory for exactly that many bytes. A message that writes another number of them is a
//! [`SizeMismatch`](EncodeError::SizeMismatch).

use core::mem::MaybeUninit;

use buffo::ChunkMut;

use super::{Context, Groto, Out, Reader, WireType};
use crate::{
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, EncodeError, NoRoom},
  marker::{ObjectMarker, Wire},
  shape::Message,
  window::Tail,
};

/// A message inside another one is its length, and then its records.
impl<T: Message> Wire<Groto> for ObjectMarker<T> {
  const WIRE_TYPE: Option<WireType> = Some(WireType::LengthDelimited);
}

/// A message in one of its shapes, as an entry point writes it: its records, with no length in front.
pub trait Body {
  /// How many bytes [`encode_body`](Self::encode_body) writes.
  fn body_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize;

  /// Writes the records.
  ///
  /// # Errors
  ///
  /// Those of the writer and of the codecs.
  fn encode_body(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError>;
}

/// A message that an entry point can read.
pub trait DecodeBody<'de>: Sized {
  /// Reads all records. The body ends where the reader does.
  ///
  /// # Errors
  ///
  /// One for each rule of the format that the input breaks, and one for each limit that it exceeds.
  fn decode_body(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError>;

  /// Reads the records of one more body of the same message into this one, which is complete by
  /// itself. A message inside another one is read so when it comes twice under
  /// [`ProtobufMerge`](crate::context::DuplicateFieldPolicy::ProtobufMerge).
  ///
  /// A shape that keeps the body that it was read from cannot do it, for two bodies make none. That is
  /// the default.
  ///
  /// # Errors
  ///
  /// By default [`DuplicateField`](DecodeErrorKind::DuplicateField), where the body begins. Otherwise
  /// those of [`decode_body`](Self::decode_body).
  fn merge_body(
    self,
    r: &mut Reader<'de>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let _ = cx;
    Err(two_bodies(r))
  }
}

/// A part of a message, as an entry point writes it. `S` is the message's selector.
pub trait PartialBody<S>: Body {
  /// How many bytes [`partial_encode_body`](Self::partial_encode_body) writes.
  fn partial_body_len(&self, sel: &S, cx: &mut SizeCx<'_, Groto>) -> usize;

  /// Writes the records of what `sel` wants. It can be everything, and it can be nothing.
  ///
  /// # Errors
  ///
  /// Those of the writer and of the codecs.
  fn partial_encode_body(
    &self,
    sel: &S,
    out: &mut Out<'_>,
    cx: &mut WriteCx<'_, Groto>,
  ) -> Result<(), EncodeError>;
}

/// A message through a selector. It is a [`Body`], so every entry point takes it:
/// `to_vec(&Projection::new(&user, &sel), &context)`.
#[derive(Debug)]
pub struct Projection<'m, T: ?Sized, S> {
  message: &'m T,
  selector: &'m S,
}

impl<'m, T: ?Sized, S> Projection<'m, T, S> {
  /// What `selector` wants of `message`.
  #[inline]
  pub const fn new(message: &'m T, selector: &'m S) -> Self {
    Self { message, selector }
  }
}

impl<T: PartialBody<S> + ?Sized, S> Body for Projection<'_, T, S> {
  #[inline]
  fn body_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    self.message.partial_body_len(self.selector, cx)
  }

  #[inline]
  fn encode_body(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    self.message.partial_encode_body(self.selector, out, cx)
  }
}

/// A part of a message that an entry point can read. `S` is the message's selector.
pub trait PartialDecodeBody<'de, S>: Sized {
  /// Reads all records, and keeps what `sel` wants. Nothing is missing in a part: a field that did not
  /// come is one that is not there. A field that is not wanted is passed over, and nothing in it is
  /// looked at but its frame.
  ///
  /// # Errors
  ///
  /// As for [`DecodeBody::decode_body`].
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &S,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError>;

  /// As [`DecodeBody::merge_body`], through the selector that this part was read through.
  ///
  /// # Errors
  ///
  /// As for [`DecodeBody::merge_body`].
  fn partial_merge_body(
    self,
    r: &mut Reader<'de>,
    sel: &S,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let _ = (sel, cx);
    Err(two_bodies(r))
  }
}

/// A shape that keeps the body that it was read from has come twice.
#[cold]
fn two_bodies(r: &Reader<'_>) -> DecodeError {
  DecodeError::new(DecodeErrorKind::DuplicateField, r.offset())
}

/// Writes the value codecs of a shape under the marker of its message, from its body codecs: the length
/// in front, and one level deeper when it is read.
///
/// ```ignore
/// grost_proto::object_codec! {
///   write [] User as User;
///   read ['de] 'de User as User;
///   write [] UserRef<'_> as User;
///   write [T: Param<Scope, Groto>] PartialPage<T> as Page<T>;
///   read_part ['de, T: Param<Scope, Groto>] 'de PartialPage<T> as Page<T>;
///   write ['a, 'b] Event<'a, 'b> as Event<'a, 'b>;
///   read ['de: 'a + 'b, 'a, 'b] 'de Event<'a, 'b> as Event<'a, 'b>;
/// }
/// ```
///
/// Each line has the generics of its impls, for a reader the lifetime of the input, the shape, and the
/// message.
///
/// | Line | From | It writes |
/// |---|---|---|
/// | `write` | [`Body`](crate::groto::Body) and [`PartialBody`](crate::groto::PartialBody) | [`Encode`](crate::codec::Encode) and [`PartialEncode`](crate::codec::PartialEncode) |
/// | `read` | [`DecodeBody`](crate::groto::DecodeBody) | [`Decode`](crate::codec::Decode) |
/// | `read_part` | [`PartialDecodeBody`](crate::groto::PartialDecodeBody) | [`PartialDecode`](crate::codec::PartialDecode) |
///
/// A schema compiler calls it, from a file that somebody commits. So its grammar changes with a
/// breaking release alone.
#[doc(hidden)]
#[macro_export]
macro_rules! object_codec {
  () => {};
  (write [$($generics:tt)*] $shape:ty as $message:ty; $($rest:tt)*) => {
    impl<$($generics)*>
      $crate::codec::Encode<$crate::groto::Groto, $crate::marker::ObjectMarker<$message>> for $shape
    {
      fn encoded_len(
        &self,
        cx: &mut $crate::context::SizeCx<'_, $crate::groto::Groto>,
      ) -> ::core::primitive::usize {
        cx.delimited(|cx| $crate::groto::Body::body_len(self, cx))
      }

      fn encode(
        &self,
        out: &mut $crate::groto::Out<'_>,
        cx: &mut $crate::context::WriteCx<'_, $crate::groto::Groto>,
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        cx.delimited(out, |out, cx| $crate::groto::Body::encode_body(self, out, cx))
      }
    }

    impl<$($generics)*>
      $crate::codec::PartialEncode<$crate::groto::Groto, $crate::marker::ObjectMarker<$message>>
      for $shape
    {
      fn partial_encoded_len(
        &self,
        sel: &<$message as $crate::shape::Selectable>::Selector,
        cx: &mut $crate::context::SizeCx<'_, $crate::groto::Groto>,
      ) -> ::core::primitive::usize {
        cx.delimited(|cx| $crate::groto::PartialBody::partial_body_len(self, sel, cx))
      }

      fn partial_encode(
        &self,
        sel: &<$message as $crate::shape::Selectable>::Selector,
        out: &mut $crate::groto::Out<'_>,
        cx: &mut $crate::context::WriteCx<'_, $crate::groto::Groto>,
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        cx.delimited(out, |out, cx| {
          $crate::groto::PartialBody::partial_encode_body(self, sel, out, cx)
        })
      }
    }

    $crate::object_codec! { $($rest)* }
  };
  (read [$($generics:tt)*] $de:lifetime $shape:ty as $message:ty; $($rest:tt)*) => {
    impl<$($generics)*>
      $crate::codec::Decode<$de, $crate::groto::Groto, $crate::marker::ObjectMarker<$message>>
      for $shape
    {
      fn decode(
        r: &mut $crate::groto::Reader<$de>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto>,
      ) -> ::core::result::Result<Self, $crate::error::DecodeError> {
        cx.nested(r, |r, cx| <Self as $crate::groto::DecodeBody<$de>>::decode_body(r, cx))
      }

      fn merge(
        self,
        r: &mut $crate::groto::Reader<$de>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto>,
      ) -> ::core::result::Result<Self, $crate::error::DecodeError> {
        cx.nested(r, |r, cx| <Self as $crate::groto::DecodeBody<$de>>::merge_body(self, r, cx))
      }
    }

    $crate::object_codec! { $($rest)* }
  };
  (read_part [$($generics:tt)*] $de:lifetime $shape:ty as $message:ty; $($rest:tt)*) => {
    impl<$($generics)*>
      $crate::codec::PartialDecode<$de, $crate::groto::Groto, $crate::marker::ObjectMarker<$message>>
      for $shape
    {
      fn partial_decode(
        r: &mut $crate::groto::Reader<$de>,
        sel: &<$message as $crate::shape::Selectable>::Selector,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto>,
      ) -> ::core::result::Result<Self, $crate::error::DecodeError> {
        cx.nested(r, |r, cx| {
          $crate::groto::PartialDecodeBody::partial_decode_body(r, sel, cx)
        })
      }

      fn partial_merge(
        self,
        r: &mut $crate::groto::Reader<$de>,
        sel: &<$message as $crate::shape::Selectable>::Selector,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto>,
      ) -> ::core::result::Result<Self, $crate::error::DecodeError> {
        cx.nested(r, |r, cx| {
          $crate::groto::PartialDecodeBody::partial_merge_body(self, r, sel, cx)
        })
      }
    }

    $crate::object_codec! { $($rest)* }
  };
}

impl DecodeCx<'_, Groto> {
  /// Reads a message that stands inside another one: its length, and then `body` over as many bytes,
  /// deeper by the levels that a `T` [counts](crate::limits::Limits::with_depth). They are given back
  /// when `body` returns.
  ///
  /// The message that an entry point was called for is no level of its own.
  ///
  /// # Errors
  ///
  /// Those of [`Reader::delimited`], [`DepthLimit`](crate::error::DecodeErrorKind::DepthLimit) at the
  /// length, and those of `body`.
  pub fn nested<'de, T>(
    &mut self,
    r: &mut Reader<'de>,
    body: impl FnOnce(&mut Reader<'de>, &mut Self) -> Result<T, DecodeError>,
  ) -> Result<T, DecodeError> {
    let at = r.offset();
    let mut inner = r.delimited()?;
    self.budget().enter::<T>(at)?;
    let read = body(&mut inner, self);
    self.budget().leave::<T>();
    read
  }
}

/// The first pass: how long the message is, and what the second pass takes over.
fn first_pass<'c, T: Body + ?Sized>(
  message: &T,
  context: &'c Context,
) -> (usize, SizeCx<'c, Groto>) {
  let mut sizes = SizeCx::new(context);
  let len = message.body_len(&mut sizes);
  (len, sizes)
}

/// Runs `write` over `out`, and checks that it writes `len` bytes. `out` is new, and has room for so
/// many, or for less where the memory of the caller does.
pub(super) fn exactly(
  len: usize,
  out: &mut Out<'_>,
  write: impl FnOnce(&mut Out<'_>) -> Result<(), EncodeError>,
) -> Result<(), EncodeError> {
  match write(out) {
    // Bytes past the promised size have no room because the promise was too small, and not because the
    // memory is.
    Err(EncodeError::NoRoom(refused))
      if out
        .mark()
        .checked_add(refused.requested())
        .is_none_or(|end| end > len) =>
    {
      Err(EncodeError::SizeMismatch)
    }
    Ok(()) if out.mark() != len => Err(EncodeError::SizeMismatch),
    written => written,
  }
}

/// The second pass, over an `out` as [`exactly`] wants it.
fn second_pass<T: Body + ?Sized>(
  message: &T,
  len: usize,
  sizes: SizeCx<'_, Groto>,
  out: &mut Out<'_>,
) -> Result<(), EncodeError> {
  let mut cx = WriteCx::after(sizes)?;
  exactly(len, out, |out| message.encode_body(out, &mut cx))?;
  cx.finish()
}

/// How many bytes the message takes.
pub fn encoded_len<T: Body + ?Sized>(message: &T, context: &Context) -> usize {
  first_pass(message, context).0
}

/// Writes the message to the front of `out`, and gives back what was written.
///
/// # Errors
///
/// [`NoRoom`](EncodeError::NoRoom) when `out` is shorter than the message, and then nothing is
/// written. Otherwise those of the message, and [`SizeMismatch`](EncodeError::SizeMismatch) when it
/// writes another number of bytes than it said.
pub fn encode<'b, T: Body + ?Sized>(
  message: &T,
  out: &'b mut [MaybeUninit<u8>],
  context: &Context,
) -> Result<&'b mut [u8], EncodeError> {
  let (len, sizes) = first_pass(message, context);
  let room = out.len();
  let memory = out.get_mut(..len).ok_or(NoRoom::new(len, room))?;
  Out::fill(memory, |out| second_pass(message, len, sizes, out))
}

/// Writes the message into a buffer of the caller's, advances it, and says by how much.
///
/// # Errors
///
/// As for [`encode`]. After an error the buffer has not advanced, and what it holds behind its
/// position means nothing.
pub fn encode_to<T: Body + ?Sized, B: ChunkMut + ?Sized>(
  message: &T,
  out: &mut B,
  context: &Context,
) -> Result<usize, EncodeError> {
  let (len, sizes) = first_pass(message, context);
  let buffer = out.buffer_mut();
  let room = buffer.len();
  let memory = buffer.get_mut(..len).ok_or(NoRoom::new(len, room))?;
  Out::fill(memory, |out| second_pass(message, len, sizes, out))?;
  out.advance_mut(len);
  Ok(len)
}

/// Writes the message behind what `buf` holds.
///
/// # Errors
///
/// As for [`encode`], where [`NoRoom`](EncodeError::NoRoom) is for a buffer that cannot grow so far.
/// After an error `buf` has the length that it had.
///
/// # Panics
///
/// As [`Window::append`](crate::window::Window::append) does, when the message is longer than any
/// buffer can be.
pub fn append<T: Body + ?Sized, B: Tail + ?Sized>(
  message: &T,
  buf: &mut B,
  context: &Context,
) -> Result<(), EncodeError> {
  let (len, sizes) = first_pass(message, context);
  Out::append(buf, len, |out| second_pass(message, len, sizes, out))
}

/// The message in a vector of its own.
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
pub fn to_vec<T: Body + ?Sized>(
  message: &T,
  context: &Context,
) -> Result<std::vec::Vec<u8>, EncodeError> {
  let mut out = std::vec::Vec::new();
  append(message, &mut out, context)?;
  Ok(out)
}

/// Reads the message that `input` holds. A shape that borrows keeps what `input` lends.
///
/// # Errors
///
/// Those of the message.
pub fn decode<'de, T: DecodeBody<'de>>(
  input: &'de [u8],
  context: &Context,
) -> Result<T, DecodeError> {
  T::decode_body(&mut Reader::new(input), &mut DecodeCx::new(context))
}

/// Reads of the message that `input` holds what `sel` wants. A shape that borrows keeps what `input`
/// lends.
///
/// # Errors
///
/// Those of the message.
pub fn partial_decode<'de, T: PartialDecodeBody<'de, S>, S>(
  input: &'de [u8],
  sel: &S,
  context: &Context,
) -> Result<T, DecodeError> {
  T::partial_decode_body(&mut Reader::new(input), sel, &mut DecodeCx::new(context))
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod parts;
#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
