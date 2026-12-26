//! Proxies for foreign types (`as = ...`) and local leaf newtypes (`leaf!`).
//!
//! A type from another crate cannot implement grost's traits in a user's crate (the orphan rule).
//! A local [`Proxy`] speaks for it by converting to and from a wire representation that grost
//! already knows:
//!
//! - [`Via<P, T>`] wraps a value (for decoding) or a reference `&T` (for encoding) without any
//!   `unsafe` cast.
//! - [`ViaItem<P>`] is an [`ItemWriter`] that encodes each foreign element through `P::to_repr`,
//!   so lists, sets, maps, and streams walk elements by reference without intermediate allocations.
//! - [`ListOf<M, W>`], [`SetOf<M, W>`], `MapOf<KM, VM, VW>`, and [`NullableOf<M, W>`] nest
//!   element writers for deeper labels such as `list(list(as = P))` and `map(value(as = P))`.
//! - [`leaf!`](crate::leaf) joins a local newtype over a number after an impl of [`Proxy`] whose
//!   `For` is the type itself.

use core::{
  borrow::Borrow,
  cmp::Ordering,
  fmt,
  hash::{Hash, Hasher},
  marker::PhantomData,
};

#[cfg(feature = "std")]
use core::hash::BuildHasher;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{
  collections::{BTreeMap, BTreeSet, VecDeque},
  vec::Vec,
};

#[cfg(any(feature = "std", feature = "alloc"))]
use crate::alloc::Allocator;
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::codec::{Elements, Entries};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::marker::MapMarker;
use crate::{
  codec::{Decode, Encode, ItemWriter, PartialDecode, PartialEncode},
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, EncodeError, Rejected},
  flavor::Flavor,
  marker::{ListMarker, NullMarker, SetMarker, Wire},
  shape::{Never, Selectable},
};

/// A local type that speaks for a foreign type (or a local leaf newtype) over a wire
/// representation `Repr` that grost already knows.
///
/// `to_repr` cannot fail and runs once in each of the two encoding passes, so `Repr` should cover
/// every value of `For` and be cheap to construct (such as a `Copy` number). `from_repr` may
/// refuse wire values that are not valid instances of `For` with [`Rejected`].
pub trait Proxy {
  /// The type held by the field.
  type For;

  /// The type that crosses the wire.
  type Repr;

  /// Whether every valid value of [`Repr`](Self::Repr) is accepted by [`from_repr`](Self::from_repr)
  /// without refusal.
  ///
  /// When `true` and `Repr` is a [`Number`](crate::numbers::Number) with `EVERY_PATTERN = true`,
  /// [`leaf!`](crate::leaf) marks the newtype with `Number::EVERY_PATTERN = true` so packed views
  /// validate fixed-width lists in constant time. Leaving this `false` (the default) checks every
  /// element via `from_repr`.
  const EVERY_PATTERN: bool = false;

  /// Converts a field value to its wire representation.
  fn to_repr(value: &Self::For) -> Self::Repr;

  /// Converts a decoded wire representation back into the field type.
  ///
  /// # Errors
  ///
  /// [`Rejected`] when `repr` is not a valid value of [`For`](Self::For).
  fn from_repr(repr: Self::Repr) -> Result<Self::For, Rejected>;
}

/// Safe view of a value (or reference) encoded and decoded through [`Proxy`] `P`.
///
/// To encode a single value without cloning or `unsafe` casts, pass `&Via::<P, _>::by_ref(value)`.
/// To decode a single value, decode `Via<P, P::For>` and unwrap with [`Via::into_inner`].
pub struct Via<P, T> {
  _proxy: PhantomData<fn() -> P>,
  value: T,
}

impl<P, T: fmt::Debug> fmt::Debug for Via<P, T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_tuple("Via").field(&self.value).finish()
  }
}

impl<P, T: Copy> Copy for Via<P, T> {}

impl<P, T: Clone> Clone for Via<P, T> {
  #[inline]
  fn clone(&self) -> Self {
    Self::new(self.value.clone())
  }
}

impl<P, T: PartialEq> PartialEq for Via<P, T> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.value == other.value
  }
}

impl<P, T: Eq> Eq for Via<P, T> {}

impl<P, T: PartialOrd> PartialOrd for Via<P, T> {
  #[inline]
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    self.value.partial_cmp(&other.value)
  }
}

impl<P, T: Ord> Ord for Via<P, T> {
  #[inline]
  fn cmp(&self, other: &Self) -> Ordering {
    self.value.cmp(&other.value)
  }
}

impl<P, T: Hash> Hash for Via<P, T> {
  #[inline]
  fn hash<H: Hasher>(&self, state: &mut H) {
    self.value.hash(state);
  }
}

impl<P, T> Via<P, T> {
  /// Wraps an owned value `T` in a `Via<P, T>`.
  #[inline]
  pub const fn new(value: T) -> Self {
    Self {
      _proxy: PhantomData,
      value,
    }
  }

  /// Borrows `value` for encoding without copying or casting.
  #[inline]
  pub const fn by_ref(value: &T) -> Via<P, &T> {
    Via {
      _proxy: PhantomData,
      value,
    }
  }

  /// Returns a shared reference to the wrapped value.
  #[inline]
  pub const fn get(&self) -> &T {
    &self.value
  }

  /// Unwraps the value.
  #[inline]
  pub fn into_inner(self) -> T {
    self.value
  }
}

impl<P: Proxy, T: Borrow<P::For>> Selectable for Via<P, T> {
  type Selector = ();
  type Null = Never;
}

impl<F, M, P, T> Encode<F, M> for Via<P, T>
where
  F: Flavor,
  M: Wire<F>,
  P: Proxy,
  P::Repr: Encode<F, M>,
  T: Borrow<P::For>,
{
  #[inline]
  fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    P::to_repr(self.value.borrow()).encoded_len(cx)
  }

  #[inline]
  fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    P::to_repr(self.value.borrow()).encode(out, cx)
  }
}

impl<F, M, P, T> PartialEncode<F, M> for Via<P, T>
where
  F: Flavor,
  M: Wire<F, Selector = ()>,
  P: Proxy,
  P::Repr: Encode<F, M>,
  T: Borrow<P::For>,
{
  #[inline]
  fn partial_encoded_len(&self, _: &(), cx: &mut SizeCx<'_, F>) -> usize {
    <Self as Encode<F, M>>::encoded_len(self, cx)
  }

  #[inline]
  fn partial_encode(
    &self,
    _: &(),
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    <Self as Encode<F, M>>::encode(self, out, cx)
  }
}

impl<'de, F, M, P, A> Decode<'de, F, M, A> for Via<P, P::For>
where
  F: Flavor,
  M: Wire<F>,
  P: Proxy,
  P::Repr: Decode<'de, F, M, A>,
{
  #[inline]
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError> {
    let at = F::offset(r);
    let repr = <P::Repr as Decode<'de, F, M, A>>::decode(r, cx)?;
    let value = P::from_repr(repr)
      .map_err(|rejected| DecodeError::new(DecodeErrorKind::Rejected(rejected), at))?;
    Ok(Self::new(value))
  }

  #[inline]
  fn merge(self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError> {
    if !M::MERGES {
      return Self::decode(r, cx);
    }
    let at = F::offset(r);
    let repr = <P::Repr as Decode<'de, F, M, A>>::merge(P::to_repr(&self.value), r, cx)?;
    let value = P::from_repr(repr)
      .map_err(|rejected| DecodeError::new(DecodeErrorKind::Rejected(rejected), at))?;
    Ok(Self::new(value))
  }
}

impl<'de, F, M, P, A> PartialDecode<'de, F, M, A> for Via<P, P::For>
where
  F: Flavor,
  M: Wire<F, Selector = ()>,
  P: Proxy,
  P::Repr: Decode<'de, F, M, A>,
{
  #[inline]
  fn partial_decode(
    r: &mut F::Reader<'de>,
    _: &(),
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError> {
    <Self as Decode<'de, F, M, A>>::decode(r, cx)
  }

  #[inline]
  fn partial_merge(
    self,
    r: &mut F::Reader<'de>,
    _: &(),
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError> {
    <Self as Decode<'de, F, M, A>>::merge(self, r, cx)
  }
}

/// Element writer that encodes each `P::For` by converting it through [`Proxy::to_repr`].
///
/// Use with [`Flavor::list_len`], [`Flavor::write_list`], [`Flavor::map_len`],
/// [`Flavor::write_map`], [`groto::stream::list_len`](crate::groto::stream::list_len),
/// [`groto::stream::write_list`](crate::groto::stream::write_list), or nested inside [`ListOf`],
/// [`SetOf`], `MapOf`, and [`NullableOf`].
pub struct ViaItem<P>(PhantomData<fn() -> P>);

impl<P> Copy for ViaItem<P> {}

impl<P> Clone for ViaItem<P> {
  #[inline]
  fn clone(&self) -> Self {
    *self
  }
}

impl<P> Default for ViaItem<P> {
  #[inline]
  fn default() -> Self {
    Self::new()
  }
}

impl<P> ViaItem<P> {
  /// Creates a [`ViaItem`] writer for proxy `P`.
  #[inline]
  pub const fn new() -> Self {
    Self(PhantomData)
  }
}

impl<F, M, P> ItemWriter<F, M, P::For> for ViaItem<P>
where
  F: Flavor,
  M: Wire<F>,
  P: Proxy,
  P::Repr: Encode<F, M>,
{
  #[inline]
  fn present(&self, _: &P::For) -> bool {
    true
  }

  #[inline]
  fn len(&self, item: &P::For, cx: &mut SizeCx<'_, F>) -> usize {
    P::to_repr(item).encoded_len(cx)
  }

  #[inline]
  fn write(
    &self,
    item: &P::For,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    P::to_repr(item).encode(out, cx)
  }
}

/// Element writer for an `Option<E>` whose present value is written by `W` under `M`.
///
/// Composes with [`ViaItem`], [`ListOf`], [`SetOf`], and `MapOf` for nested nullable labels such
/// as `list(nullable(as = P))` or `list(nullable(list(as = P)))`.
pub struct NullableOf<M, W> {
  inner: W,
  _marker: PhantomData<fn() -> M>,
}

impl<M, W: Copy> Copy for NullableOf<M, W> {}

impl<M, W: Clone> Clone for NullableOf<M, W> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
      _marker: PhantomData,
    }
  }
}

impl<M, W: Default> Default for NullableOf<M, W> {
  #[inline]
  fn default() -> Self {
    Self::new(W::default())
  }
}

impl<M, W> NullableOf<M, W> {
  /// Wraps element writer `inner` for `Option<_>` elements under [`NullMarker<M>`].
  #[inline]
  pub const fn new(inner: W) -> Self {
    Self {
      inner,
      _marker: PhantomData,
    }
  }
}

impl<F, M, E, W> ItemWriter<F, NullMarker<M>, Option<E>> for NullableOf<M, W>
where
  F: Flavor,
  M: Wire<F>,
  W: ItemWriter<F, M, E>,
{
  #[inline]
  fn present(&self, item: &Option<E>) -> bool {
    item.as_ref().is_some_and(|v| self.inner.present(v))
  }

  #[inline]
  fn len(&self, item: &Option<E>, cx: &mut SizeCx<'_, F>) -> usize {
    match item {
      Some(value) => self.inner.len(value, cx),
      None => F::null_len::<M>(),
    }
  }

  #[inline]
  fn write(
    &self,
    item: &Option<E>,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    match item {
      Some(value) => self.inner.write(value, out, cx),
      None => F::write_null::<M>(out),
    }
  }
}

/// Element writer for a list container whose elements are written by `W` under `M`.
///
/// Supports slices `[E]`, arrays `[E; N]`, and (with heap tiers) `Vec<E, A>`, `VecDeque<E>`,
/// `Box<[E], A>`, `Rc<[E]>`, `Arc<[E]>`, `packvec::Vec<E, S, A>`, and optional-feature list
/// containers. Nest arbitrarily for labels such as `list(list(as = P))`.
pub struct ListOf<M, W> {
  inner: W,
  _marker: PhantomData<fn() -> M>,
}

impl<M, W: Copy> Copy for ListOf<M, W> {}

impl<M, W: Clone> Clone for ListOf<M, W> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
      _marker: PhantomData,
    }
  }
}

impl<M, W: Default> Default for ListOf<M, W> {
  #[inline]
  fn default() -> Self {
    Self::new(W::default())
  }
}

impl<M, W> ListOf<M, W> {
  /// Wraps element writer `inner` for list containers under [`ListMarker<M>`].
  #[inline]
  pub const fn new(inner: W) -> Self {
    Self {
      inner,
      _marker: PhantomData,
    }
  }
}

macro_rules! list_of_impl {
  ([$($gen:tt)*] $ty:ty, $elem:ty) => {
    impl<F, M, W, $($gen)*> ItemWriter<F, ListMarker<M>, $ty> for ListOf<M, W>
    where
      F: Flavor,
      M: Wire<F>,
      W: ItemWriter<F, M, $elem>,
    {
      #[inline]
      fn present(&self, _: &$ty) -> bool {
        true
      }

      #[inline]
      fn len(&self, item: &$ty, cx: &mut SizeCx<'_, F>) -> usize {
        F::list_len::<M, $elem, W, _>(item.iter(), &self.inner, cx)
      }

      #[inline]
      fn write(
        &self,
        item: &$ty,
        out: &mut F::Writer<'_>,
        cx: &mut WriteCx<'_, F>,
      ) -> Result<(), EncodeError> {
        F::write_list::<M, $elem, W, _>(item.iter(), &self.inner, out, cx)
      }
    }
  };
}

list_of_impl!([E][E], E);
list_of_impl!([E, const N: usize] [E; N], E);
list_of_impl!([E, S: packvec::InlineSize, A: crate::alloc::Allocator] packvec::Vec<E, S, A>, E);

#[cfg(feature = "arrayvec_0_7")]
list_of_impl!([E, const N: usize] arrayvec_0_7::ArrayVec<E, N>, E);

#[cfg(feature = "smallvec_1")]
list_of_impl!([E, const N: usize] smallvec_1::SmallVec<[E; N]>, E);

#[cfg(any(feature = "std", feature = "alloc"))]
list_of_impl!([E, A: Allocator] Vec<E, A>, E);
#[cfg(any(feature = "std", feature = "alloc"))]
list_of_impl!([E] VecDeque<E>, E);
#[cfg(any(feature = "std", feature = "alloc"))]
list_of_impl!([E, A: Allocator] std::boxed::Box<[E], A>, E);
#[cfg(any(feature = "std", feature = "alloc"))]
list_of_impl!([E] std::rc::Rc<[E]>, E);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
list_of_impl!([E] std::sync::Arc<[E]>, E);
#[cfg(all(feature = "triomphe_0_1", target_has_atomic = "ptr"))]
list_of_impl!([E] triomphe_0_1::Arc<[E]>, E);

/// Element writer for a set container whose elements are written by `W` under `M`.
pub struct SetOf<M, W> {
  inner: W,
  _marker: PhantomData<fn() -> M>,
}

impl<M, W: Copy> Copy for SetOf<M, W> {}

impl<M, W: Clone> Clone for SetOf<M, W> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
      _marker: PhantomData,
    }
  }
}

impl<M, W: Default> Default for SetOf<M, W> {
  #[inline]
  fn default() -> Self {
    Self::new(W::default())
  }
}

impl<M, W> SetOf<M, W> {
  /// Wraps element writer `inner` for set containers under [`SetMarker<M>`].
  #[inline]
  pub const fn new(inner: W) -> Self {
    Self {
      inner,
      _marker: PhantomData,
    }
  }
}

macro_rules! set_of_impl {
  ([$($gen:tt)*] $ty:ty, $elem:ty) => {
    impl<F, M, W, $($gen)*> ItemWriter<F, SetMarker<M>, $ty> for SetOf<M, W>
    where
      F: Flavor,
      M: Wire<F>,
      W: ItemWriter<F, M, $elem>,
    {
      #[inline]
      fn present(&self, _: &$ty) -> bool {
        true
      }

      #[inline]
      fn len(&self, item: &$ty, cx: &mut SizeCx<'_, F>) -> usize {
        F::list_len::<M, $elem, W, _>(item.iter(), &self.inner, cx)
      }

      #[inline]
      fn write(
        &self,
        item: &$ty,
        out: &mut F::Writer<'_>,
        cx: &mut WriteCx<'_, F>,
      ) -> Result<(), EncodeError> {
        F::write_list::<M, $elem, W, _>(item.iter(), &self.inner, out, cx)
      }
    }
  };
}

set_of_impl!([E][E], E);
#[cfg(any(feature = "std", feature = "alloc"))]
set_of_impl!([E] BTreeSet<E>, E);
#[cfg(any(feature = "std", feature = "alloc"))]
set_of_impl!([E, A: Allocator] Vec<E, A>, E);
#[cfg(feature = "std")]
set_of_impl!([E, S] std::collections::HashSet<E, S>, E);
#[cfg(feature = "indexmap_2")]
set_of_impl!([E, S] indexmap_2::IndexSet<E, S>, E);

/// Element writer for a map container whose keys are written as `KM` and whose values are written
/// by `VW` under `VM`.
///
/// Composes with [`ViaItem`], [`ListOf`], [`SetOf`], and [`NullableOf`] for nested map labels such
/// as `map(value(as = P))` or `map(value(list(as = P)))`.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub struct MapOf<KM, VM, VW> {
  value: VW,
  _markers: PhantomData<fn() -> (KM, VM)>,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<KM, VM, VW: Copy> Copy for MapOf<KM, VM, VW> {}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<KM, VM, VW: Clone> Clone for MapOf<KM, VM, VW> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      value: self.value.clone(),
      _markers: PhantomData,
    }
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<KM, VM, VW: Default> Default for MapOf<KM, VM, VW> {
  #[inline]
  fn default() -> Self {
    Self::new(VW::default())
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<KM, VM, VW> MapOf<KM, VM, VW> {
  /// Wraps value writer `value` for map containers under [`MapMarker<KM, VM>`].
  #[inline]
  pub const fn new(value: VW) -> Self {
    Self {
      value,
      _markers: PhantomData,
    }
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
macro_rules! map_of_impl {
  ([$($gen:tt)*] $ty:ty, |$map:ident| $iter:expr) => {
    impl<F, KM, VM, K, V, VW, $($gen)*> ItemWriter<F, MapMarker<KM, VM>, $ty>
      for MapOf<KM, VM, VW>
    where
      F: Flavor,
      KM: Wire<F>,
      VM: Wire<F>,
      K: Encode<F, KM>,
      VW: ItemWriter<F, VM, V>,
    {
      #[inline]
      fn present(&self, _: &$ty) -> bool {
        true
      }

      #[inline]
      fn len(&self, item: &$ty, cx: &mut SizeCx<'_, F>) -> usize {
        let $map = item;
        F::map_len::<KM, VM, K, V, VW, _>($iter, &self.value, cx)
      }

      #[inline]
      fn write(
        &self,
        item: &$ty,
        out: &mut F::Writer<'_>,
        cx: &mut WriteCx<'_, F>,
      ) -> Result<(), EncodeError> {
        let $map = item;
        F::write_map::<KM, VM, K, V, VW, _>($iter, &self.value, out, cx)
      }
    }
  };
}

#[cfg(any(feature = "std", feature = "alloc"))]
map_of_impl!([] BTreeMap<K, V>, |m| m.iter());
#[cfg(any(feature = "std", feature = "alloc"))]
map_of_impl!([A: Allocator] Vec<(K, V), A>, |m| m.iter().map(|(k, v)| (k, v)));
#[cfg(feature = "std")]
map_of_impl!([S] std::collections::HashMap<K, V, S>, |m| m.iter());
#[cfg(feature = "indexmap_2")]
map_of_impl!([S] indexmap_2::IndexMap<K, V, S>, |m| m.iter());

/// Hidden nested decoders for deeper labels such as `list(list(as = P))` and `map(value(as = P))`.
///
/// Generated code calls these through [`groto::field`](crate::groto::field) and
/// [`Flavor::read_list`] / [`Flavor::read_map`]. They carry the same budget and allocator guarantees
/// as the standard container decoders, without exposing sink internals in the public API.
#[doc(hidden)]
pub mod sinks {
  use super::*;
  use crate::codec::{Each, Put};

  /// Decodes one value through [`Proxy`] `P` under marker `M`.
  #[inline]
  pub fn decode_via<'de, F, M, P, A>(
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<P::For, DecodeError>
  where
    F: Flavor,
    M: Wire<F>,
    P: Proxy,
    P::Repr: Decode<'de, F, M, A>,
  {
    <Via<P, P::For> as Decode<'de, F, M, A>>::decode(r, cx).map(Via::into_inner)
  }

  /// Decodes one `Option<T>` element whose present value is read by `one`.
  #[inline]
  pub fn decode_option<'de, F, T, A>(
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F, A>,
    one: impl FnOnce(&mut F::Reader<'de>, &mut DecodeCx<'_, F, A>) -> Result<T, DecodeError>,
  ) -> Result<Option<T>, DecodeError>
  where
    F: Flavor,
  {
    one(r, cx).map(Some)
  }

  /// Null handler for a non-nullable nested element.
  #[inline]
  pub fn no_null<F: Flavor, T, A>(
    _: usize,
    _: &mut DecodeCx<'_, F, A>,
  ) -> Result<Option<T>, DecodeError> {
    Ok(None)
  }

  /// Null handler for a nullable nested element (`Option<T>`).
  #[inline]
  pub fn some_none<F: Flavor, T, A>(
    _: usize,
    _: &mut DecodeCx<'_, F, A>,
  ) -> Result<Option<Option<T>>, DecodeError> {
    Ok(Some(None))
  }

  /// Decodes a fixed-length array `[T; N]` using custom element `null` and `one` decoders.
  pub fn decode_array<'de, F, M, T, A, const N: usize>(
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F, A>,
    null: impl Fn(usize, &mut DecodeCx<'_, F, A>) -> Result<Option<T>, DecodeError>,
    one: impl FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F, A>) -> Result<T, DecodeError>,
  ) -> Result<[T; N], DecodeError>
  where
    F: Flavor,
    M: Wire<F>,
  {
    struct ArrayPut<T, const N: usize> {
      slots: [Option<T>; N],
      filled: usize,
    }

    impl<T, const N: usize> Put<T> for &mut ArrayPut<T, N> {
      #[inline]
      fn reserve<B>(
        &mut self,
        n: usize,
        at: usize,
        _: &mut crate::limits::Budget<B>,
      ) -> Result<(), DecodeError> {
        if n > N {
          return Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, at));
        }
        if n < N {
          return Err(DecodeError::new(DecodeErrorKind::LengthMismatch, at));
        }
        Ok(())
      }

      #[inline]
      fn room_for<B>(
        &mut self,
        _: &T,
        at: usize,
        _: &mut crate::limits::Budget<B>,
      ) -> Result<(), DecodeError> {
        if self.filled >= N {
          return Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, at));
        }
        Ok(())
      }

      #[inline]
      fn put(&mut self, item: T, at: usize) -> Result<(), DecodeError> {
        let Some(slot) = self.slots.get_mut(self.filled) else {
          return Err(DecodeError::new(DecodeErrorKind::CapacityExceeded, at));
        };
        *slot = Some(item);
        self.filled += 1;
        Ok(())
      }
    }

    let at = F::offset(r);
    let mut put = ArrayPut::<T, N> {
      slots: [const { None }; N],
      filled: 0,
    };
    F::read_list::<M, _, _>(r, &mut Each::new(null, one, &mut put), cx)?;
    if put.filled != N {
      return Err(DecodeError::new(DecodeErrorKind::LengthMismatch, at));
    }
    Ok(
      put
        .slots
        .map(|slot| slot.expect("every slot of the array was filled")),
    )
  }

  /// Decodes a `Vec<T, A>` in `cx`'s allocator using custom element `null` and `one` decoders.
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub fn decode_vec<'de, F, M, T, A>(
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F, A>,
    null: impl Fn(usize, &mut DecodeCx<'_, F, A>) -> Result<Option<T>, DecodeError>,
    one: impl FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F, A>) -> Result<T, DecodeError>,
  ) -> Result<Vec<T, A>, DecodeError>
  where
    F: Flavor,
    M: Wire<F>,
    A: Allocator + Clone,
  {
    let mut items = cx.budget().list();
    F::read_list::<M, _, _>(r, &mut Each::new(null, one, &mut items), cx)?;
    Ok(items)
  }

  /// Decodes a `BTreeSet<T>` under `Global` using custom element `null` and `one` decoders.
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub fn decode_btree_set<'de, F, M, T>(
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F>,
    null: impl Fn(usize, &mut DecodeCx<'_, F>) -> Result<Option<T>, DecodeError>,
    one: impl FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F>) -> Result<T, DecodeError>,
  ) -> Result<BTreeSet<T>, DecodeError>
  where
    F: Flavor,
    M: Wire<F>,
    T: Ord,
  {
    use crate::{context::Flags, limits::Budget, shape::tree};

    struct SetPut<'s, T> {
      set: &'s mut BTreeSet<T>,
      refuse: bool,
    }

    impl<T: Ord> Put<T> for SetPut<'_, T> {
      #[inline]
      fn reserve<B>(
        &mut self,
        n: usize,
        at: usize,
        budget: &mut Budget<B>,
      ) -> Result<(), DecodeError> {
        budget.charge_elements(1, tree::memory::<T, ()>(n), at)
      }

      #[inline]
      fn room_for<B>(
        &mut self,
        item: &T,
        at: usize,
        budget: &mut Budget<B>,
      ) -> Result<(), DecodeError> {
        let growth = tree::growth::<T, ()>(self.set.len());
        if growth == 0 || self.set.contains(item) {
          return Ok(());
        }
        budget.charge_elements(1, growth, at)
      }

      #[inline]
      fn put(&mut self, item: T, at: usize) -> Result<(), DecodeError> {
        if self.set.insert(item) || !self.refuse {
          Ok(())
        } else {
          Err(DecodeError::new(DecodeErrorKind::DuplicateElement, at))
        }
      }
    }

    let mut set = BTreeSet::new();
    let put = SetPut {
      refuse: cx.has(Flags::ERR_ON_DUPLICATED_KEYS),
      set: &mut set,
    };
    F::read_list::<M, _, _>(r, &mut Each::new(null, one, put), cx)?;
    Ok(set)
  }

  /// Decodes a `BTreeMap<K, V>` under `Global` using custom key and value decoders.
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub fn decode_btree_map<'de, F, KM, VM, K, V>(
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F>,
    one_key: impl FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F>) -> Result<K, DecodeError>,
    null_val: impl Fn(usize, &mut DecodeCx<'_, F>) -> Result<Option<V>, DecodeError>,
    one_val: impl FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F>) -> Result<V, DecodeError>,
  ) -> Result<BTreeMap<K, V>, DecodeError>
  where
    F: Flavor,
    KM: Wire<F>,
    VM: Wire<F>,
    K: Ord,
  {
    use crate::{
      codec::{Pairs, PutEntry},
      context::Flags,
      limits::Budget,
      shape::tree,
    };

    struct MapPut<'m, K, V> {
      map: &'m mut BTreeMap<K, V>,
      refuse: bool,
    }

    impl<K: Ord, V> PutEntry<K, V> for MapPut<'_, K, V> {
      #[inline]
      fn reserve<B>(
        &mut self,
        n: usize,
        at: usize,
        budget: &mut Budget<B>,
      ) -> Result<(), DecodeError> {
        budget.charge_elements(1, tree::memory::<K, V>(n), at)
      }

      #[inline]
      fn room_for<B>(
        &mut self,
        key: &K,
        at: usize,
        budget: &mut Budget<B>,
      ) -> Result<(), DecodeError> {
        let growth = tree::growth::<K, V>(self.map.len());
        if growth == 0 || self.map.contains_key(key) {
          return Ok(());
        }
        budget.charge_elements(1, growth, at)
      }

      #[inline]
      fn refuses(&self, key: &K) -> bool {
        self.refuse && self.map.contains_key(key)
      }

      #[inline]
      fn put(&mut self, key: K, value: V, _: usize) -> Result<(), DecodeError> {
        self.map.insert(key, value);
        Ok(())
      }
    }

    let mut map = BTreeMap::new();
    let put = MapPut {
      refuse: cx.has(Flags::ERR_ON_DUPLICATED_MAP_KEYS),
      map: &mut map,
    };
    let mut sink = Pairs::new(one_key, null_val, one_val, put);
    F::read_map::<KM, VM, _, _>(r, &mut sink, cx)?;
    Ok(map)
  }

  /// Decodes a borrowed map `Vec<(K, V), A>` in `cx`'s allocator using custom key and value
  /// decoders.
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub fn decode_map_vec<'de, F, KM, VM, K, V, A>(
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F, A>,
    one_key: impl FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F, A>) -> Result<K, DecodeError>,
    null_val: impl Fn(usize, &mut DecodeCx<'_, F, A>) -> Result<Option<V>, DecodeError>,
    one_val: impl FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F, A>) -> Result<V, DecodeError>,
  ) -> Result<Vec<(K, V), A>, DecodeError>
  where
    F: Flavor,
    KM: Wire<F>,
    VM: Wire<F>,
    A: Allocator + Clone,
  {
    use crate::codec::Pairs;

    let mut items = cx.budget().list();
    let mut sink = Pairs::new(one_key, null_val, one_val, &mut items);
    F::read_map::<KM, VM, _, _>(r, &mut sink, cx)?;
    Ok(items)
  }

  /// Decodes a `HashMap<K, V, S>` under `Global` using custom key and value decoders.
  #[cfg(feature = "std")]
  pub fn decode_hash_map<'de, F, KM, VM, K, V, S>(
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F>,
    one_key: impl FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F>) -> Result<K, DecodeError>,
    null_val: impl Fn(usize, &mut DecodeCx<'_, F>) -> Result<Option<V>, DecodeError>,
    one_val: impl FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F>) -> Result<V, DecodeError>,
  ) -> Result<std::collections::HashMap<K, V, S>, DecodeError>
  where
    F: Flavor,
    KM: Wire<F>,
    VM: Wire<F>,
    K: Eq + Hash,
    S: BuildHasher + Default,
  {
    use std::collections::HashMap;

    use crate::{
      codec::{Pairs, PutEntry},
      context::Flags,
      limits::Budget,
      shape::table,
    };

    struct HashMapPut<'m, K, V, S> {
      map: &'m mut HashMap<K, V, S>,
      refuse: bool,
    }

    impl<K: Eq + Hash, V, S: BuildHasher> PutEntry<K, V> for HashMapPut<'_, K, V, S> {
      #[inline]
      fn reserve<B>(
        &mut self,
        n: usize,
        at: usize,
        budget: &mut Budget<B>,
      ) -> Result<(), DecodeError> {
        if n == 0 {
          return Ok(());
        }
        let bytes =
          table::memory::<(K, V)>(n).ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
        budget.charge_elements(1, bytes, at)?;
        self
          .map
          .try_reserve(n)
          .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))
      }

      #[inline]
      fn room_for<B>(
        &mut self,
        key: &K,
        at: usize,
        budget: &mut Budget<B>,
      ) -> Result<(), DecodeError> {
        if self.map.len() < self.map.capacity() || self.map.contains_key(key) {
          return Ok(());
        }
        let growth = table::growth::<(K, V)>(self.map.capacity(), self.map.len())
          .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
        budget.charge_elements(1, growth, at)?;
        self
          .map
          .try_reserve(1)
          .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))
      }

      #[inline]
      fn refuses(&self, key: &K) -> bool {
        self.refuse && self.map.contains_key(key)
      }

      #[inline]
      fn put(&mut self, key: K, value: V, at: usize) -> Result<(), DecodeError> {
        if self.map.len() == self.map.capacity() && !self.map.contains_key(&key) {
          return Err(DecodeError::new(DecodeErrorKind::LengthMismatch, at));
        }
        self.map.insert(key, value);
        Ok(())
      }
    }

    let mut map = HashMap::with_hasher(S::default());
    let put = HashMapPut {
      refuse: cx.has(Flags::ERR_ON_DUPLICATED_MAP_KEYS),
      map: &mut map,
    };
    let mut sink = Pairs::new(one_key, null_val, one_val, put);
    F::read_map::<KM, VM, _, _>(r, &mut sink, cx)?;
    Ok(map)
  }

  /// Element sink that adapts any `FnMut` decoder into [`Elements`] for `Vec<T, A>`.
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub fn read_list_into<'de, F, M, A>(
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F, A>,
    sink: &mut impl Elements<'de, F, A>,
  ) -> Result<(), DecodeError>
  where
    F: Flavor,
    M: Wire<F>,
  {
    F::read_list::<M, _, _>(r, sink, cx)
  }

  /// Entry sink helper delegating to [`Flavor::read_map`].
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub fn read_map_into<'de, F, KM, VM, A>(
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F, A>,
    sink: &mut impl Entries<'de, F, A>,
  ) -> Result<(), DecodeError>
  where
    F: Flavor,
    KM: Wire<F>,
    VM: Wire<F>,
  {
    F::read_map::<KM, VM, _, _>(r, sink, cx)
  }
}

/// Joins a local leaf newtype over a number with grost, after implementing [`Proxy`] with
/// `For = Self` and a [`Number`](crate::numbers::Number) as `Repr`:
///
/// ```
/// use grost_proto::{error::Rejected, proxy::Proxy};
///
/// #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
/// pub struct UserId(pub u64);
///
/// impl Proxy for UserId {
///   type For = Self;
///   type Repr = u64;
///   const EVERY_PATTERN: bool = true;
///
///   fn to_repr(value: &Self) -> u64 {
///     value.0
///   }
///
///   fn from_repr(repr: u64) -> Result<Self, Rejected> {
///     Ok(Self(repr))
///   }
/// }
///
/// grost_proto::leaf!(UserId: Groto);
/// ```
///
/// The macro writes `Selectable`, `OwnedShape`, `Complete`, `Keep`, `IntoOwnedShape`, and
/// [`Number`](crate::numbers::Number) once, and for each named flavor writes generic marker codecs
/// (`Encode`, `PartialEncode`, `Decode`, `PartialDecode`) together with `Encodable` and `Shape`.
/// Because the codecs are generic over any marker `M: Wire<F>` that `Repr` supports, the newtype
/// automatically inherits every encoding option (`WithWire`, `WithPacked`, `Repacked`) of `Repr`.
#[macro_export]
macro_rules! leaf {
  ($ty:ty: $($flavor:ident),+ $(,)?) => {
    $crate::__whole_leaf!($ty);
    $crate::__copied_leaf!($ty);

    impl $crate::numbers::Number for $ty
    where
      $ty: $crate::proxy::Proxy<For = $ty>,
      <$ty as $crate::proxy::Proxy>::Repr: $crate::numbers::Number,
    {
      type Raw = <<$ty as $crate::proxy::Proxy>::Repr as $crate::numbers::Number>::Raw;

      const EVERY_PATTERN: ::core::primitive::bool =
        <$ty as $crate::proxy::Proxy>::EVERY_PATTERN
          && <<$ty as $crate::proxy::Proxy>::Repr as $crate::numbers::Number>::EVERY_PATTERN;

      #[inline]
      fn from_raw(raw: Self::Raw) -> ::core::option::Option<Self> {
        let repr =
          <<$ty as $crate::proxy::Proxy>::Repr as $crate::numbers::Number>::from_raw(raw)?;
        <$ty as $crate::proxy::Proxy>::from_repr(repr).ok()
      }
    }

    $(
      $crate::leaf!(@flavor $ty: $flavor);
    )+
  };
  (@flavor $ty:ty: Groto) => {
    impl<__M> $crate::codec::Encode<$crate::groto::Groto, __M> for $ty
    where
      __M: $crate::marker::Wire<$crate::groto::Groto>,
      $ty: $crate::proxy::Proxy<For = $ty>,
      <$ty as $crate::proxy::Proxy>::Repr: $crate::codec::Encode<$crate::groto::Groto, __M>,
    {
      #[inline]
      fn encoded_len(
        &self,
        cx: &mut $crate::context::SizeCx<'_, $crate::groto::Groto>,
      ) -> ::core::primitive::usize {
        <<$ty as $crate::proxy::Proxy>::Repr as $crate::codec::Encode<$crate::groto::Groto, __M>>::encoded_len(
          &<$ty as $crate::proxy::Proxy>::to_repr(self),
          cx,
        )
      }

      #[inline]
      fn encode(
        &self,
        out: &mut $crate::groto::Out<'_>,
        cx: &mut $crate::context::WriteCx<'_, $crate::groto::Groto>,
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        <<$ty as $crate::proxy::Proxy>::Repr as $crate::codec::Encode<$crate::groto::Groto, __M>>::encode(
          &<$ty as $crate::proxy::Proxy>::to_repr(self),
          out,
          cx,
        )
      }
    }

    impl<__M> $crate::codec::PartialEncode<$crate::groto::Groto, __M> for $ty
    where
      __M: $crate::marker::Wire<$crate::groto::Groto, Selector = ()>,
      $ty: $crate::proxy::Proxy<For = $ty>,
      <$ty as $crate::proxy::Proxy>::Repr: $crate::codec::Encode<$crate::groto::Groto, __M>,
    {
      #[inline]
      fn partial_encoded_len(
        &self,
        _: &(),
        cx: &mut $crate::context::SizeCx<'_, $crate::groto::Groto>,
      ) -> ::core::primitive::usize {
        <Self as $crate::codec::Encode<$crate::groto::Groto, __M>>::encoded_len(self, cx)
      }

      #[inline]
      fn partial_encode(
        &self,
        _: &(),
        out: &mut $crate::groto::Out<'_>,
        cx: &mut $crate::context::WriteCx<'_, $crate::groto::Groto>,
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        <Self as $crate::codec::Encode<$crate::groto::Groto, __M>>::encode(self, out, cx)
      }
    }

    impl<'de, __M, __A> $crate::codec::Decode<'de, $crate::groto::Groto, __M, __A> for $ty
    where
      __M: $crate::marker::Wire<$crate::groto::Groto>,
      $ty: $crate::proxy::Proxy<For = $ty>,
      <$ty as $crate::proxy::Proxy>::Repr:
        $crate::codec::Decode<'de, $crate::groto::Groto, __M, __A>,
    {
      #[inline]
      fn decode(
        r: &mut $crate::groto::Reader<'de>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, __A>,
      ) -> ::core::result::Result<Self, $crate::error::DecodeError> {
        let at = r.offset();
        let repr = <<$ty as $crate::proxy::Proxy>::Repr as $crate::codec::Decode<
          'de,
          $crate::groto::Groto,
          __M,
          __A,
        >>::decode(r, cx)?;
        <$ty as $crate::proxy::Proxy>::from_repr(repr).map_err(|rejected| {
          $crate::error::DecodeError::new($crate::error::DecodeErrorKind::Rejected(rejected), at)
        })
      }
    }

    impl<'de, __M, __A> $crate::codec::PartialDecode<'de, $crate::groto::Groto, __M, __A> for $ty
    where
      __M: $crate::marker::Wire<$crate::groto::Groto, Selector = ()>,
      $ty: $crate::proxy::Proxy<For = $ty>,
      <$ty as $crate::proxy::Proxy>::Repr:
        $crate::codec::Decode<'de, $crate::groto::Groto, __M, __A>,
    {
      #[inline]
      fn partial_decode(
        r: &mut $crate::groto::Reader<'de>,
        _: &(),
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, __A>,
      ) -> ::core::result::Result<Self, $crate::error::DecodeError> {
        <Self as $crate::codec::Decode<'de, $crate::groto::Groto, __M, __A>>::decode(r, cx)
      }
    }

    $crate::__number_shape!(
      $crate::groto::Groto,
      $ty,
      <<$ty as $crate::proxy::Proxy>::Repr as $crate::shape::Encodable<$crate::groto::Groto>>::Value,
      <<$ty as $crate::proxy::Proxy>::Repr as $crate::shape::Encodable<$crate::groto::Groto>>::Single,
      <<$ty as $crate::proxy::Proxy>::Repr as $crate::shape::Encodable<$crate::groto::Groto>>::Element
    );
  };
}

#[cfg(test)]
mod tests;
