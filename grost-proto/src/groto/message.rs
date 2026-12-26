//! A message: its records, and the functions that write one and read one.
//!
//! A message is written in two passes. The first says how long it is, and the second writes into
//! memory for exactly that many bytes. A message that writes another number of them is a
//! [`SizeMismatch`](EncodeError::SizeMismatch).

use core::{convert::Infallible, mem::MaybeUninit};

use buffo::ChunkMut;
use vitrina::Presence;

use super::{
  Context, Groto, Out, Reader, WireType,
  field::{self, Head},
  stream::{self, StreamIds},
};
use crate::{
  alloc::{Allocator, Global},
  codec::{EachEntry, EachRef, Encode, PartialEncode},
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, EncodeError, NoRoom},
  marker::{ObjectMarker, Wire},
  selector::{Selector, Want},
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
pub trait DecodeBody<'de, A = Global>: Sized {
  /// Reads all records. The body ends where the reader does.
  ///
  /// # Errors
  ///
  /// One for each rule of the format that the input breaks, and one for each limit that it exceeds.
  fn decode_body(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>)
  -> Result<Self, DecodeError>;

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
    cx: &mut DecodeCx<'_, Groto, A>,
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

/// What *everything* is for a shape, for whoever writes it whole.
#[doc(hidden)]
pub trait Whole {
  /// The selector whose [`ALL`](Selector::ALL) writes every field of this shape.
  type Selector: Selector;
}

/// A message in one of its shapes, as its fields are written through a selector `S`. [`Body`] and
/// [`PartialBody`] come from [`Whole`] and this trait, so a shape that has both needs nothing else
/// to be written.
#[doc(hidden)]
pub trait WriteFields<S> {
  /// Hands each field to `to`, in the order of the tags, with what `sel` wants of it.
  ///
  /// It runs twice: the first pass adds up the lengths, and the second one writes. So it has to do the
  /// same each time.
  ///
  /// # Errors
  ///
  /// The first one of `to`.
  fn write_fields<P: Pass>(&self, sel: &S, to: &mut P) -> Result<(), P::Stop>;
}

mod sealed {
  pub trait Sealed {}
}

/// One pass over the fields of a message: the one that adds up their lengths, or the one that writes
/// them.
///
/// `None` is a field that is not there, and writes nothing. So does a field that is not wanted.
#[doc(hidden)]
pub trait Pass: sealed::Sealed {
  /// Why it goes no further.
  type Stop;

  /// A field with one value, or a container in one packed record. It is written as `M`.
  ///
  /// # Errors
  ///
  /// Those of the writer and of the codec of `T`.
  fn field<M, T>(
    &mut self,
    head: &Head,
    value: Option<&T>,
    want: Want<'_, M::Selector>,
  ) -> Result<(), Self::Stop>
  where
    M: Wire<Groto>,
    T: PartialEncode<Groto, M> + ?Sized;

  /// A list or a set that is written as a stream: a record for each element, as `M`.
  ///
  /// # Errors
  ///
  /// As for [`field`](Self::field).
  fn list<M, E, L>(
    &mut self,
    ids: &StreamIds,
    list: Option<&L>,
    want: Want<'_, M::Selector>,
  ) -> Result<(), Self::Stop>
  where
    M: Wire<Groto>,
    E: PartialEncode<Groto, M> + ?Sized,
    L: EachRef<E> + ?Sized;

  /// A map that is written as a stream: a record for each entry, with its key as `KM` and its value as
  /// `VM`.
  ///
  /// # Errors
  ///
  /// As for [`field`](Self::field).
  fn map<KM, VM, K, V, C>(
    &mut self,
    ids: &StreamIds,
    map: Option<&C>,
    want: Want<'_, VM::Selector>,
  ) -> Result<(), Self::Stop>
  where
    KM: Wire<Groto>,
    VM: Wire<Groto>,
    K: Encode<Groto, KM>,
    V: PartialEncode<Groto, VM>,
    C: EachEntry<K, V> + ?Sized;

  /// A three-state field with one value or a packed container, written as `M`, or cleared with
  /// `null`.
  ///
  /// # Errors
  ///
  /// As for [`field`](Self::field).
  fn presence_field<M, T>(
    &mut self,
    head: &Head,
    null: &Head,
    value: Presence<&T>,
    want: Want<'_, M::Selector>,
  ) -> Result<(), Self::Stop>
  where
    M: Wire<Groto>,
    T: PartialEncode<Groto, M> + ?Sized;

  /// A three-state list or set that is written as a stream, or cleared with `null`.
  ///
  /// # Errors
  ///
  /// As for [`field`](Self::field).
  fn presence_list<M, E, L>(
    &mut self,
    ids: &StreamIds,
    null: &Head,
    list: Presence<&L>,
    want: Want<'_, M::Selector>,
  ) -> Result<(), Self::Stop>
  where
    M: Wire<Groto>,
    E: PartialEncode<Groto, M> + ?Sized,
    L: EachRef<E> + ?Sized;

  /// A three-state map that is written as a stream, or cleared with `null`.
  ///
  /// # Errors
  ///
  /// As for [`field`](Self::field).
  fn presence_map<KM, VM, K, V, C>(
    &mut self,
    ids: &StreamIds,
    null: &Head,
    map: Presence<&C>,
    want: Want<'_, VM::Selector>,
  ) -> Result<(), Self::Stop>
  where
    KM: Wire<Groto>,
    VM: Wire<Groto>,
    K: Encode<Groto, KM>,
    V: PartialEncode<Groto, VM>,
    C: EachEntry<K, V> + ?Sized;
}

impl<T: Whole + WriteFields<<T as Whole>::Selector> + ?Sized> Body for T {
  fn body_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    let mut pass = Measure { len: 0, cx };
    let Ok(()) = self.write_fields(&<T as Whole>::Selector::ALL, &mut pass);
    pass.len
  }

  fn encode_body(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    self.write_fields(&<T as Whole>::Selector::ALL, &mut Write { out, cx })
  }
}

impl<T: Body + WriteFields<S> + ?Sized, S: Selector> PartialBody<S> for T {
  fn partial_body_len(&self, sel: &S, cx: &mut SizeCx<'_, Groto>) -> usize {
    let mut pass = Measure { len: 0, cx };
    let Ok(()) = self.write_fields(sel, &mut pass);
    pass.len
  }

  fn partial_encode_body(
    &self,
    sel: &S,
    out: &mut Out<'_>,
    cx: &mut WriteCx<'_, Groto>,
  ) -> Result<(), EncodeError> {
    self.write_fields(sel, &mut Write { out, cx })
  }
}

/// The first pass.
struct Measure<'p, 'c> {
  len: usize,
  cx: &'p mut SizeCx<'c, Groto>,
}

/// The second pass.
struct Write<'p, 'b, 'c> {
  out: &'p mut Out<'b>,
  cx: &'p mut WriteCx<'c, Groto>,
}

impl sealed::Sealed for Measure<'_, '_> {}
impl sealed::Sealed for Write<'_, '_, '_> {}

impl Pass for Measure<'_, '_> {
  type Stop = Infallible;

  #[inline]
  fn field<M, T>(
    &mut self,
    head: &Head,
    value: Option<&T>,
    want: Want<'_, M::Selector>,
  ) -> Result<(), Infallible>
  where
    M: Wire<Groto>,
    T: PartialEncode<Groto, M> + ?Sized,
  {
    let len = field::len_through::<M, T>(head, value, want, self.cx);
    self.len = self.len.saturating_add(len);
    Ok(())
  }

  #[inline]
  fn list<M, E, L>(
    &mut self,
    ids: &StreamIds,
    list: Option<&L>,
    want: Want<'_, M::Selector>,
  ) -> Result<(), Infallible>
  where
    M: Wire<Groto>,
    E: PartialEncode<Groto, M> + ?Sized,
    L: EachRef<E> + ?Sized,
  {
    let len = stream::list_len_through::<M, E, L>(ids, list, want, self.cx);
    self.len = self.len.saturating_add(len);
    Ok(())
  }

  #[inline]
  fn map<KM, VM, K, V, C>(
    &mut self,
    ids: &StreamIds,
    map: Option<&C>,
    want: Want<'_, VM::Selector>,
  ) -> Result<(), Infallible>
  where
    KM: Wire<Groto>,
    VM: Wire<Groto>,
    K: Encode<Groto, KM>,
    V: PartialEncode<Groto, VM>,
    C: EachEntry<K, V> + ?Sized,
  {
    let len = stream::map_len_through::<KM, VM, K, V, C>(ids, map, want, self.cx);
    self.len = self.len.saturating_add(len);
    Ok(())
  }

  #[inline]
  fn presence_field<M, T>(
    &mut self,
    head: &Head,
    null: &Head,
    value: Presence<&T>,
    want: Want<'_, M::Selector>,
  ) -> Result<(), Infallible>
  where
    M: Wire<Groto>,
    T: PartialEncode<Groto, M> + ?Sized,
  {
    let len = field::len_presence_through::<M, T>(head, null, value, want, self.cx);
    self.len = self.len.saturating_add(len);
    Ok(())
  }

  #[inline]
  fn presence_list<M, E, L>(
    &mut self,
    ids: &StreamIds,
    null: &Head,
    list: Presence<&L>,
    want: Want<'_, M::Selector>,
  ) -> Result<(), Infallible>
  where
    M: Wire<Groto>,
    E: PartialEncode<Groto, M> + ?Sized,
    L: EachRef<E> + ?Sized,
  {
    let len = stream::presence_list_len_through::<M, E, L>(ids, null, list, want, self.cx);
    self.len = self.len.saturating_add(len);
    Ok(())
  }

  #[inline]
  fn presence_map<KM, VM, K, V, C>(
    &mut self,
    ids: &StreamIds,
    null: &Head,
    map: Presence<&C>,
    want: Want<'_, VM::Selector>,
  ) -> Result<(), Infallible>
  where
    KM: Wire<Groto>,
    VM: Wire<Groto>,
    K: Encode<Groto, KM>,
    V: PartialEncode<Groto, VM>,
    C: EachEntry<K, V> + ?Sized,
  {
    let len = stream::presence_map_len_through::<KM, VM, K, V, C>(ids, null, map, want, self.cx);
    self.len = self.len.saturating_add(len);
    Ok(())
  }
}

impl Pass for Write<'_, '_, '_> {
  type Stop = EncodeError;

  #[inline]
  fn field<M, T>(
    &mut self,
    head: &Head,
    value: Option<&T>,
    want: Want<'_, M::Selector>,
  ) -> Result<(), EncodeError>
  where
    M: Wire<Groto>,
    T: PartialEncode<Groto, M> + ?Sized,
  {
    field::put_through::<M, T>(head, value, want, self.out, self.cx)
  }

  #[inline]
  fn list<M, E, L>(
    &mut self,
    ids: &StreamIds,
    list: Option<&L>,
    want: Want<'_, M::Selector>,
  ) -> Result<(), EncodeError>
  where
    M: Wire<Groto>,
    E: PartialEncode<Groto, M> + ?Sized,
    L: EachRef<E> + ?Sized,
  {
    stream::write_list_through::<M, E, L>(ids, list, want, self.out, self.cx)
  }

  #[inline]
  fn map<KM, VM, K, V, C>(
    &mut self,
    ids: &StreamIds,
    map: Option<&C>,
    want: Want<'_, VM::Selector>,
  ) -> Result<(), EncodeError>
  where
    KM: Wire<Groto>,
    VM: Wire<Groto>,
    K: Encode<Groto, KM>,
    V: PartialEncode<Groto, VM>,
    C: EachEntry<K, V> + ?Sized,
  {
    stream::write_map_through::<KM, VM, K, V, C>(ids, map, want, self.out, self.cx)
  }

  #[inline]
  fn presence_field<M, T>(
    &mut self,
    head: &Head,
    null: &Head,
    value: Presence<&T>,
    want: Want<'_, M::Selector>,
  ) -> Result<(), EncodeError>
  where
    M: Wire<Groto>,
    T: PartialEncode<Groto, M> + ?Sized,
  {
    field::put_presence_through::<M, T>(head, null, value, want, self.out, self.cx)
  }

  #[inline]
  fn presence_list<M, E, L>(
    &mut self,
    ids: &StreamIds,
    null: &Head,
    list: Presence<&L>,
    want: Want<'_, M::Selector>,
  ) -> Result<(), EncodeError>
  where
    M: Wire<Groto>,
    E: PartialEncode<Groto, M> + ?Sized,
    L: EachRef<E> + ?Sized,
  {
    stream::write_presence_list_through::<M, E, L>(ids, null, list, want, self.out, self.cx)
  }

  #[inline]
  fn presence_map<KM, VM, K, V, C>(
    &mut self,
    ids: &StreamIds,
    null: &Head,
    map: Presence<&C>,
    want: Want<'_, VM::Selector>,
  ) -> Result<(), EncodeError>
  where
    KM: Wire<Groto>,
    VM: Wire<Groto>,
    K: Encode<Groto, KM>,
    V: PartialEncode<Groto, VM>,
    C: EachEntry<K, V> + ?Sized,
  {
    stream::write_presence_map_through::<KM, VM, K, V, C>(ids, null, map, want, self.out, self.cx)
  }
}

/// A part of a message that an entry point can read. `S` is the message's selector.
pub trait PartialDecodeBody<'de, S, A = Global>: Sized {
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
    cx: &mut DecodeCx<'_, Groto, A>,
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
    cx: &mut DecodeCx<'_, Groto, A>,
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

/// Writes what follows from the body codecs of a message under groto.
///
/// ```ignore
/// grost_proto::groto_codec! {
///   message [] User;
///   shapes [] 'a User = PartialUser, UserRef<'a>, PartialUserRef<'a>;
/// }
/// grost_proto::groto_codec! {
///   message [T: EncodeParam<Scope, Groto>] Page<T>;
///   shapes [T: Param<Scope, Groto>] 'a Page<T> = PartialPage<T>, PageRef<'a, T>, PartialPageRef<'a, T>;
/// }
/// grost_proto::groto_codec! {
///   message ['a, 'b] Event<'a, 'b>;
///   read ['de: 'a + 'b, 'a, 'b] 'de Event<'a, 'b> as Event<'a, 'b>;
/// }
/// grost_proto::groto_codec! {
///   message [A: Allocator] Trade<A>;
///   shapes [A: Allocator + Clone] in A: 'a Trade<A> = PartialTrade<A>, TradeRef<'a, A>, PartialTradeRef<'a, A>;
/// }
/// grost_proto::groto_codec! {
///   message [] Price;
///   shapes [] for [A: Allocator + Clone] in A: 'a Price = PartialPrice, PriceRef<'a>, PartialPriceRef<'a>;
/// }
/// ```
///
/// Each line has the generics of its impls first. The value codecs stand under the marker of the message:
/// the length in front of the body, and deeper by what the message counts when it is read.
///
/// A line that reads can name the allocator that the message is read under, with `in`. Without it
/// that is the default one. Where the parameter for it is none of the message's own, as with one
/// that owns no memory, it stands behind `for`. No impl that writes may have it. If there are
/// generics in front of it, they end with a comma.
///
/// | Line | From | It writes |
/// |---|---|---|
/// | `message` | the message | `Encodable`, and what `write` does |
/// | `shapes` | the lifetime of the input, the message, and its three other shapes | `Shape`, and what the lines below do for all of them |
/// | `write` | `Body` and `PartialBody` | `Encode` and `PartialEncode` |
/// | `read` | the lifetime of the input, and `DecodeBody` | `Decode` |
/// | `read_part` | the same, and `PartialDecodeBody` | `PartialDecode` |
///
/// The last three are there for a type with one shape.
///
/// The derive calls it, and the two are released in one step. So it can change in any release.
#[doc(hidden)]
#[macro_export]
macro_rules! groto_codec {
  () => {};
  (message [$($generics:tt)*] $message:ty; $($rest:tt)*) => {
    // A struct that borrows names its lifetimes, and each stands here once.
    #[allow(single_use_lifetimes)]
    impl<$($generics)*> $crate::shape::Encodable<$crate::groto::Groto> for $message {
      type Value = $crate::marker::ObjectMarker<Self>;
      type Single = $crate::marker::ObjectMarker<Self>;
      type Element = $crate::marker::ObjectMarker<Self>;
      const STREAM_ELEMENT: ::core::option::Option<$crate::groto::WireType> =
        ::core::option::Option::None;
    }

    $crate::groto_codec! { write [$($generics)*] $message as $message; $($rest)* }
  };
  (message [$($generics:tt)*] $message:ty as [$($sel:tt)*] $marker:ty; $($rest:tt)*) => {
    #[allow(single_use_lifetimes)]
    impl<$($generics)*> $crate::shape::Encodable<$crate::groto::Groto> for $message {
      type Value = $crate::marker::ObjectMarker<Self>;
      type Single = $crate::marker::ObjectMarker<Self>;
      type Element = $crate::marker::ObjectMarker<Self>;
      const STREAM_ELEMENT: ::core::option::Option<$crate::groto::WireType> =
        ::core::option::Option::None;
    }

    $crate::groto_codec! { write [$($generics)* $($sel)*] $message as $marker; $($rest)* }
  };
  (
    shapes [$($generics:tt)*] $a:lifetime
      $message:ty = $part:ty, $lent:ty, $lent_part:ty;
    $($rest:tt)*
  ) => {
    $crate::groto_codec! {
      shapes [$($generics)*] in $crate::alloc::Global: $a $message = $part, $lent, $lent_part;
      $($rest)*
    }
  };
  (
    shapes [$($generics:tt)*] $(for [$($reader:tt)*])? in $alloc:ty: $a:lifetime
      $message:ty = $part:ty, $lent:ty, $lent_part:ty $(where [$($where:tt)*])?;
    $($rest:tt)*
  ) => {
    $crate::groto_codec! {
      @shape [$($generics)*] $(for [$($reader)*])? in $alloc: $a $message = $part, $lent, $lent_part $(where [$($where)*])?;
      read [$a, $($generics)*] for [$($($reader)*)?] in $alloc: $a $message as $message $(where [$($where)*])?;
      write [$($generics)*] $part as $message $(where [$($where)*])?;
      read_part [$a, $($generics)*] for [$($($reader)*)?] in $alloc: $a $part as $message $(where [$($where)*])?;
      write [$a, $($generics)*] $lent as $message $(where [$($where)*])?;
      write [$a, $($generics)*] $lent_part as $message $(where [$($where)*])?;
      $($rest)*
    }
  };
  (
    shapes [$($generics:tt)*] $(for [$($reader:tt)*])? in $alloc:ty: $a:lifetime
      $message:ty = $part:ty, $lent:ty, $lent_part:ty
      as [$($sel:tt)*] $marker:ty $(where [$($where:tt)*])?;
    $($rest:tt)*
  ) => {
    $crate::groto_codec! {
      @shape [$($generics)*] $(for [$($reader)*])? in $alloc: $a $message = $part, $lent, $lent_part $(where [$($where)*])?;
      read [$a, $($generics)*] for [$($($reader)*)?] in $alloc: $a $message as $message $(where [$($where)*])?;
      write [$($generics)* $($sel)*] $part as $marker $(where [$($where)*])?;
      read_part [$a, $($generics)* $($sel)*] for [$($($reader)*)?] in $alloc: $a $part as $marker $(where [$($where)*])?;
      write [$a, $($generics)* $($sel)*] $lent as $marker $(where [$($where)*])?;
      write [$a, $($generics)* $($sel)*] $lent_part as $marker $(where [$($where)*])?;
      $($rest)*
    }
  };
  (
    @shape [$($generics:tt)*] $(for [$($reader:tt)*])? in $alloc:ty: $a:lifetime
      $message:ty = $part:ty, $lent:ty, $lent_part:ty $(where [$($where:tt)*])?;
    $($rest:tt)*
  ) => {
    impl<$($generics)* $($($reader)*)?> $crate::shape::Shape<$crate::groto::Groto, $alloc>
      for $message
    $(where $($where)*)?
    {
      type Ref<$a>
        = $lent
      where
        Self: $a;
      type PartialRef<$a>
        = $lent_part
      where
        Self: $a;
      type PartialRefValue<$a>
        = $lent_part
      where
        Self: $a;
      type ListRef<$a>
        = $crate::groto::__private::Vec<$lent, $alloc>
      where
        Self: $a;
      type NullListRef<$a>
        = $crate::groto::__private::Vec<::core::option::Option<$lent>, $alloc>
      where
        Self: $a;
      type PartialListRef<$a>
        = $crate::groto::__private::Vec<$lent_part, $alloc>
      where
        Self: $a;
      type NullPartialListRef<$a>
        = $crate::groto::__private::Vec<::core::option::Option<$lent_part>, $alloc>
      where
        Self: $a;

      #[inline]
      fn decode_ref<$a>(
        r: &mut $crate::groto::Reader<$a>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, $alloc>,
      ) -> ::core::result::Result<$lent, $crate::error::DecodeError>
      where
        Self: $a,
      {
        cx.nested(r, <$lent as $crate::groto::DecodeBody<$a, $alloc>>::decode_body)
      }

      #[inline]
      fn decode_ref_element<$a>(
        r: &mut $crate::groto::Reader<$a>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, $alloc>,
      ) -> ::core::result::Result<$lent, $crate::error::DecodeError>
      where
        Self: $a,
      {
        cx.nested(r, <$lent as $crate::groto::DecodeBody<$a, $alloc>>::decode_body)
      }

      #[inline]
      fn decode_partial_ref<$a>(
        r: &mut $crate::groto::Reader<$a>,
        sel: &<Self as $crate::shape::Selectable>::Selector,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, $alloc>,
      ) -> ::core::result::Result<$lent_part, $crate::error::DecodeError>
      where
        Self: $a,
      {
        cx.nested(r, |r, cx| {
          <$lent_part as $crate::groto::PartialDecodeBody<$a, _, $alloc>>::partial_decode_body(
            r, sel, cx,
          )
        })
      }

      #[inline]
      fn decode_partial_ref_single<$a>(
        r: &mut $crate::groto::Reader<$a>,
        sel: &<Self as $crate::shape::Selectable>::Selector,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, $alloc>,
      ) -> ::core::result::Result<$lent_part, $crate::error::DecodeError>
      where
        Self: $a,
      {
        cx.nested(r, |r, cx| {
          <$lent_part as $crate::groto::PartialDecodeBody<$a, _, $alloc>>::partial_decode_body(
            r, sel, cx,
          )
        })
      }

      #[inline]
      fn decode_partial_ref_element<$a>(
        r: &mut $crate::groto::Reader<$a>,
        sel: &<Self as $crate::shape::Selectable>::Selector,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, $alloc>,
      ) -> ::core::result::Result<$lent_part, $crate::error::DecodeError>
      where
        Self: $a,
      {
        cx.nested(r, |r, cx| {
          <$lent_part as $crate::groto::PartialDecodeBody<$a, _, $alloc>>::partial_decode_body(
            r, sel, cx,
          )
        })
      }
    }

    $crate::groto_codec! { $($rest)* }
  };
  (write [$($generics:tt)*] $shape:ty as $message:ty $(where [$($where:tt)*])?; $($rest:tt)*) => {
    // `shapes` gives the lifetime of the input to each of these, and an impl can name it once alone.
    #[allow(single_use_lifetimes)]
    impl<$($generics)*>
      $crate::codec::Encode<$crate::groto::Groto, $crate::marker::ObjectMarker<$message>> for $shape
    $(where $($where)*)?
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

    #[allow(single_use_lifetimes)]
    impl<$($generics)*>
      $crate::codec::PartialEncode<$crate::groto::Groto, $crate::marker::ObjectMarker<$message>>
      for $shape
    $(where $($where)*)?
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

    $crate::groto_codec! { $($rest)* }
  };
  (read [$($generics:tt)*] $de:lifetime $shape:ty as $message:ty $(where [$($where:tt)*])?; $($rest:tt)*) => {
    $crate::groto_codec! {
      read [$($generics)*] in $crate::alloc::Global: $de $shape as $message $(where [$($where)*])?;
      $($rest)*
    }
  };
  (
    read [$($generics:tt)*] $(for [$($reader:tt)*])? in $alloc:ty: $de:lifetime
      $shape:ty as $message:ty $(where [$($where:tt)*])?;
    $($rest:tt)*
  ) => {
    #[allow(single_use_lifetimes)]
    impl<$($generics)* $($($reader)*)?>
      $crate::codec::Decode<
        $de,
        $crate::groto::Groto,
        $crate::marker::ObjectMarker<$message>,
        $alloc,
      > for $shape
    $(where $($where)*)?
    {
      fn decode(
        r: &mut $crate::groto::Reader<$de>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, $alloc>,
      ) -> ::core::result::Result<Self, $crate::error::DecodeError> {
        cx.nested(r, |r, cx| <Self as $crate::groto::DecodeBody<$de, $alloc>>::decode_body(r, cx))
      }

      fn merge(
        self,
        r: &mut $crate::groto::Reader<$de>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, $alloc>,
      ) -> ::core::result::Result<Self, $crate::error::DecodeError> {
        cx.nested(r, |r, cx| {
          <Self as $crate::groto::DecodeBody<$de, $alloc>>::merge_body(self, r, cx)
        })
      }
    }

    $crate::groto_codec! { $($rest)* }
  };
  (read_part [$($generics:tt)*] $de:lifetime $shape:ty as $message:ty $(where [$($where:tt)*])?; $($rest:tt)*) => {
    $crate::groto_codec! {
      read_part [$($generics)*] in $crate::alloc::Global: $de $shape as $message $(where [$($where)*])?;
      $($rest)*
    }
  };
  (
    read_part [$($generics:tt)*] $(for [$($reader:tt)*])? in $alloc:ty: $de:lifetime
      $shape:ty as $message:ty $(where [$($where:tt)*])?;
    $($rest:tt)*
  ) => {
    #[allow(single_use_lifetimes)]
    impl<$($generics)* $($($reader)*)?>
      $crate::codec::PartialDecode<
        $de,
        $crate::groto::Groto,
        $crate::marker::ObjectMarker<$message>,
        $alloc,
      > for $shape
    $(where $($where)*)?
    {
      fn partial_decode(
        r: &mut $crate::groto::Reader<$de>,
        sel: &<$message as $crate::shape::Selectable>::Selector,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, $alloc>,
      ) -> ::core::result::Result<Self, $crate::error::DecodeError> {
        cx.nested(r, |r, cx| {
          $crate::groto::PartialDecodeBody::partial_decode_body(r, sel, cx)
        })
      }

      fn partial_merge(
        self,
        r: &mut $crate::groto::Reader<$de>,
        sel: &<$message as $crate::shape::Selectable>::Selector,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, $alloc>,
      ) -> ::core::result::Result<Self, $crate::error::DecodeError> {
        cx.nested(r, |r, cx| {
          $crate::groto::PartialDecodeBody::partial_merge_body(self, r, sel, cx)
        })
      }
    }

    $crate::groto_codec! { $($rest)* }
  };
}

impl<A> DecodeCx<'_, Groto, A> {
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
    self.deeper::<T, _>(at, |cx| body(&mut inner, cx))
  }
}

/// The first pass: how long the message is, and what the second pass takes over.
#[inline]
fn measure<'c, T: Body + ?Sized>(
  message: &T,
  mut sizes: SizeCx<'c, Groto>,
) -> (usize, SizeCx<'c, Groto>) {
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
#[inline]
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

/// How many bytes the message takes. It keeps no list of lengths, and asks no allocator.
pub fn encoded_len<T: Body + ?Sized>(message: &T, context: &Context) -> usize {
  let mut sizes = SizeCx::counting(context);
  message.body_len(&mut sizes)
}

#[inline]
fn encode_with<'b, T: Body + ?Sized>(
  message: &T,
  out: &'b mut [MaybeUninit<u8>],
  sizes: SizeCx<'_, Groto>,
) -> Result<&'b mut [u8], EncodeError> {
  let (len, sizes) = measure(message, sizes);
  let room = out.len();
  let memory = out.get_mut(..len).ok_or(NoRoom::new(len, room))?;
  Out::fill(memory, |out| second_pass(message, len, sizes, out))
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
  encode_with(message, out, SizeCx::new(context))
}

/// As [`encode`], where lengths behind the sixteenth take their memory from `alloc`. Refused
/// memory is no error: the bytes stay the same.
///
/// # Errors
///
/// As for [`encode`].
pub fn encode_in<'b, T: Body + ?Sized>(
  message: &T,
  out: &'b mut [MaybeUninit<u8>],
  context: &Context,
  alloc: &dyn Allocator,
) -> Result<&'b mut [u8], EncodeError> {
  encode_with(message, out, SizeCx::new_in(context, alloc))
}

#[inline]
fn encode_to_with<T: Body + ?Sized, B: ChunkMut + ?Sized>(
  message: &T,
  out: &mut B,
  sizes: SizeCx<'_, Groto>,
) -> Result<usize, EncodeError> {
  let (len, sizes) = measure(message, sizes);
  let buffer = out.buffer_mut();
  let room = buffer.len();
  let memory = buffer.get_mut(..len).ok_or(NoRoom::new(len, room))?;
  Out::fill(memory, |out| second_pass(message, len, sizes, out))?;
  out.advance_mut(len);
  Ok(len)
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
  encode_to_with(message, out, SizeCx::new(context))
}

/// As [`encode_to`], where lengths behind the sixteenth take their memory from `alloc`. Refused
/// memory is no error: the bytes stay the same.
///
/// # Errors
///
/// As for [`encode_to`].
pub fn encode_to_in<T: Body + ?Sized, B: ChunkMut + ?Sized>(
  message: &T,
  out: &mut B,
  context: &Context,
  alloc: &dyn Allocator,
) -> Result<usize, EncodeError> {
  encode_to_with(message, out, SizeCx::new_in(context, alloc))
}

#[inline]
fn append_with<T: Body + ?Sized, B: Tail + ?Sized>(
  message: &T,
  buf: &mut B,
  sizes: SizeCx<'_, Groto>,
) -> Result<(), EncodeError> {
  let (len, sizes) = measure(message, sizes);
  Out::append(buf, len, |out| second_pass(message, len, sizes, out))
}

/// Writes the message behind what `buf` holds.
///
/// # Errors
///
/// As for [`encode`], where [`NoRoom`](EncodeError::NoRoom) is for a buffer that cannot grow so
/// far, and for one whose allocator gives no memory. After an error `buf` has the length that it
/// had.
pub fn append<T: Body + ?Sized, B: Tail + ?Sized>(
  message: &T,
  buf: &mut B,
  context: &Context,
) -> Result<(), EncodeError> {
  append_with(message, buf, SizeCx::new(context))
}

/// As [`append`], where lengths behind the sixteenth take their memory from `alloc`. Refused
/// memory for those lengths is no error: the bytes stay the same. The buffer itself still grows in
/// its own allocator.
///
/// # Errors
///
/// As for [`append`].
pub fn append_in<T: Body + ?Sized, B: Tail + ?Sized>(
  message: &T,
  buf: &mut B,
  context: &Context,
  alloc: &dyn Allocator,
) -> Result<(), EncodeError> {
  append_with(message, buf, SizeCx::new_in(context, alloc))
}

/// The message in a vector of its own, over the default allocator. For one over another allocator
/// make it, and call [`append_in`].
///
/// # Errors
///
/// As for [`append`].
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

/// Reads the message that `input` holds. A shape that borrows keeps what `input` lends. What it
/// takes besides comes from the default allocator.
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

/// As [`decode`], from `alloc`. The lists and boxes of the message, and its longer texts and bytes,
/// take their memory there, and nothing else takes any. The module [`alloc`](crate::alloc) says
/// which type is read under which allocator.
///
/// # Errors
///
/// Those of the message, and [`OutOfMemory`](DecodeErrorKind::OutOfMemory) where `alloc` gives no
/// more.
pub fn decode_in<'de, T: DecodeBody<'de, A>, A>(
  input: &'de [u8],
  context: &Context,
  alloc: A,
) -> Result<T, DecodeError> {
  T::decode_body(
    &mut Reader::new(input),
    &mut DecodeCx::new_in(context, alloc),
  )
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

/// As [`partial_decode`], from `alloc`, as [`decode_in`] says it.
///
/// # Errors
///
/// As for [`decode_in`].
pub fn partial_decode_in<'de, T: PartialDecodeBody<'de, S, A>, S, A>(
  input: &'de [u8],
  sel: &S,
  context: &Context,
  alloc: A,
) -> Result<T, DecodeError> {
  let cx = &mut DecodeCx::new_in(context, alloc);
  T::partial_decode_body(&mut Reader::new(input), sel, cx)
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod parts;
#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
