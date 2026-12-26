//! `HashMap<K, V, S>` and `HashSet<T, S>`.
//!
//! Both keep their hasher type `S` and take memory from [`Global`] alone.
//!
//! # Iteration order and untrusted input
//!
//! Hash containers iterate in arbitrary order: two equal maps or sets may produce different wire
//! bytes, and a single value may encode differently across runs. When decoding untrusted input,
//! use a keyed hasher (the default `std::collections::hash_map::RandomState` is one) so key
//! lookups stay linear.

use core::hash::{BuildHasher, Hash};
use std::{
  collections::{HashMap, HashSet},
  vec::Vec,
};

use crate::{
  alloc::{Allocator, Global},
  codec::{Decode, Each, EachEntry, EachRef, Grow, Pairs, PartialDecode, Put, PutEntry, ReadList},
  context::{DecodeCx, Flags},
  error::{CompleteError, DecodeError, DecodeErrorKind, Edited},
  flavor::Flavor,
  limits::Budget,
  marker::{KeyMarker, MapMarker, SetMarker, Wire},
  shape::{
    Complete, Encodable, IntoOwnedList, IntoOwnedShape, Keep, Never, OwnedShape, Selectable, Shape,
    list::{one_form, vec_lists},
    map::written_map,
    set::written_set,
    table,
  },
};

written_map!([, S] HashMap<K, V, S>, |map| map.iter());
written_set!([, S] HashSet<T, S>);

impl<K, V, S> EachEntry<K, V> for HashMap<K, V, S> {
  #[inline]
  fn each<X>(&self, mut f: impl FnMut(&K, &V) -> Result<(), X>) -> Result<(), X> {
    self.iter().try_for_each(|(key, value)| f(key, value))
  }
}

impl<K: Selectable<Null = Never>, V: Selectable, S> Selectable for HashMap<K, V, S> {
  type Selector = V::Selector;
  type Null = Never;
}

impl<K: OwnedShape + Selectable<Null = Never> + Eq + Hash, V: OwnedShape, S> OwnedShape
  for HashMap<K, V, S>
{
  type Partial = HashMap<K, V::Partial, S>;
  type PartialValue = HashMap<K, V::Partial, S>;
}

/// Maps each value of `map` through `f`, charging the growth of the hash table first.
fn mapped<K: Eq + Hash, V, W, S: BuildHasher + Default>(
  map: HashMap<K, V, S>,
  budget: &mut Budget,
  mut f: impl FnMut(V, &mut Budget) -> Result<W, CompleteError>,
) -> Result<HashMap<K, W, S>, CompleteError> {
  let count = map.len();
  let old = table::memory::<(K, V)>(count).unwrap_or(usize::MAX);
  let new = table::memory::<(K, W)>(count).ok_or(CompleteError::MemoryLimit)?;
  budget.charge_growth_of(old, new)?;
  let mut mapped = HashMap::with_hasher(S::default());
  mapped
    .try_reserve(count)
    .map_err(|_| CompleteError::OutOfMemory)?;
  for (key, value) in map {
    mapped.insert(key, f(value, budget)?);
  }
  Ok(mapped)
}

impl<K, V, S> Complete for HashMap<K, V, S>
where
  K: OwnedShape + Selectable<Null = Never> + Eq + Hash,
  V: Complete,
  S: BuildHasher + Default,
{
  fn into_partial(self, budget: &mut Budget) -> Result<Self::Partial, CompleteError> {
    mapped(self, budget, V::into_partial)
  }

  fn into_partial_value(
    self,
    budget: &mut Budget,
  ) -> Result<Option<Self::PartialValue>, CompleteError> {
    Complete::into_partial(self, budget).map(Some)
  }

  fn complete(partial: Self::Partial, budget: &mut Budget) -> Result<Self, CompleteError> {
    mapped(partial, budget, V::complete)
  }

  fn complete_value(
    partial: Self::PartialValue,
    budget: &mut Budget,
  ) -> Result<Self, CompleteError> {
    Self::complete(partial, budget)
  }
}

impl<Sel, K, V: Keep<Sel>, S> Keep<Sel> for HashMap<K, V, S> {
  fn keep(&mut self, sel: &Sel) -> Result<(), Edited> {
    self.values_mut().try_for_each(|value| value.keep(sel))
  }
}

impl<F, K, V, S> Encodable<F> for HashMap<K, V, S>
where
  F: Flavor,
  K: Encodable<F> + Selectable<Null = Never>,
  V: Encodable<F>,
  <K as Encodable<F>>::Element: KeyMarker,
{
  type Value = MapMarker<<K as Encodable<F>>::Element, <V as Encodable<F>>::Element>;
  type Single = MapMarker<<K as Encodable<F>>::Element, <V as Encodable<F>>::Element>;
  type Element = MapMarker<<K as Encodable<F>>::Element, <V as Encodable<F>>::Element>;
  const STREAM_ELEMENT: Option<F::WireType> = Some(F::MAP);
}

/// Puts entries into a hash map, charging and reserving fallibly before each allocation.
struct UniqueMap<'m, K, V, S> {
  map: &'m mut HashMap<K, V, S>,
  refuse: bool,
}

impl<'m, K, V, S> UniqueMap<'m, K, V, S> {
  fn new<F: Flavor, A>(map: &'m mut HashMap<K, V, S>, cx: &DecodeCx<'_, F, A>) -> Self {
    Self {
      map,
      refuse: cx.has(Flags::ERR_ON_DUPLICATED_MAP_KEYS),
    }
  }
}

impl<K: Eq + Hash, V, S: BuildHasher> UniqueMap<'_, K, V, S> {
  fn put_whole(&mut self, (key, value): (K, V), at: usize) -> Result<(), DecodeError> {
    if self.map.len() == self.map.capacity() && !self.map.contains_key(&key) {
      return Err(DecodeError::new(DecodeErrorKind::LengthMismatch, at));
    }
    if self.map.insert(key, value).is_none() || !self.refuse {
      Ok(())
    } else {
      Err(DecodeError::new(DecodeErrorKind::DuplicateKey, at))
    }
  }
}

impl<K: Eq + Hash, V, S: BuildHasher> PutEntry<K, V> for UniqueMap<'_, K, V, S> {
  #[inline]
  fn reserve<A>(&mut self, n: usize, at: usize, budget: &mut Budget<A>) -> Result<(), DecodeError> {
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
  fn room_for<A>(&mut self, key: &K, at: usize, budget: &mut Budget<A>) -> Result<(), DecodeError> {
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

/// Puts the entries of `more` into `map`. Each error stands at `at`.
fn unite_maps<F: Flavor, K: Eq + Hash, V, S: BuildHasher>(
  mut map: HashMap<K, V, S>,
  more: HashMap<K, V, S>,
  at: usize,
  cx: &mut DecodeCx<'_, F>,
) -> Result<HashMap<K, V, S>, DecodeError> {
  if more.is_empty() {
    return Ok(map);
  }
  if map.is_empty() {
    return Ok(more);
  }
  let refuse = cx.has(Flags::ERR_ON_DUPLICATED_MAP_KEYS);
  let mut added = 0_usize;
  for key in more.keys() {
    if map.contains_key(key) {
      if refuse {
        return Err(DecodeError::new(DecodeErrorKind::DuplicateKey, at));
      }
    } else {
      added += 1;
    }
  }
  if added > 0 {
    let target = map
      .len()
      .checked_add(added)
      .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
    if target > map.capacity() {
      let paid_a = table::memory::<(K, V)>(map.capacity()).unwrap_or(usize::MAX);
      let paid_b = table::memory::<(K, V)>(more.capacity()).unwrap_or(usize::MAX);
      let needed = table::memory::<(K, V)>(target)
        .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
      let extra = needed.saturating_sub(paid_a).saturating_sub(paid_b);
      cx.budget().charge_elements(1, extra, at)?;
      map
        .try_reserve(added)
        .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))?;
    }
  }
  for (key, value) in more {
    map.insert(key, value);
  }
  Ok(map)
}

/// Decodes a hash map under [`Global`]. Iteration order is arbitrary; use a keyed hasher for
/// untrusted input.
impl<'de, F, KM, VM, K, V, S> Decode<'de, F, MapMarker<KM, VM>> for HashMap<K, V, S>
where
  F: Flavor,
  KM: Wire<F>,
  VM: Wire<F>,
  K: Decode<'de, F, KM> + Eq + Hash,
  V: Decode<'de, F, VM>,
  S: BuildHasher + Default,
{
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    let mut map = HashMap::with_hasher(S::default());
    let put = UniqueMap::new(&mut map, cx);
    let mut sink = Pairs::new(K::decode, V::null, V::decode, put);
    F::read_map::<KM, VM, _, _>(r, &mut sink, cx)?;
    Ok(map)
  }

  fn merge(self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    let at = F::offset(r);
    let more = <Self as Decode<'de, F, MapMarker<KM, VM>>>::decode(r, cx)?;
    unite_maps(self, more, at, cx)
  }
}

impl<'de, F, KM, VM, K, V, S> PartialDecode<'de, F, MapMarker<KM, VM>> for HashMap<K, V, S>
where
  F: Flavor,
  KM: Wire<F>,
  VM: Wire<F>,
  K: Decode<'de, F, KM> + Eq + Hash,
  V: PartialDecode<'de, F, VM>,
  S: BuildHasher + Default,
{
  fn partial_decode(
    r: &mut F::Reader<'de>,
    sel: &VM::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    let mut map = HashMap::with_hasher(S::default());
    let put = UniqueMap::new(&mut map, cx);
    let value = |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>| V::partial_decode(r, sel, cx);
    F::read_map::<KM, VM, _, _>(r, &mut Pairs::new(K::decode, V::null, value, put), cx)?;
    Ok(map)
  }

  fn partial_merge(
    self,
    r: &mut F::Reader<'de>,
    sel: &VM::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    let at = F::offset(r);
    let more = <Self as PartialDecode<'de, F, MapMarker<KM, VM>>>::partial_decode(r, sel, cx)?;
    unite_maps(self, more, at, cx)
  }
}

impl<'a, F: Flavor, K: Eq + Hash, V, S: BuildHasher + Default> Grow<'a, F, (K, V)>
  for HashMap<K, V, S>
{
  fn grow(
    container: &mut Option<Self>,
    item: (K, V),
    at: usize,
    _: F::Record<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError> {
    let map = container.get_or_insert_with(|| HashMap::with_hasher(S::default()));
    let mut put = UniqueMap::new(map, cx);
    if put.refuses(&item.0) {
      return Err(DecodeError::new(DecodeErrorKind::DuplicateKey, at));
    }
    put.room_for(&item.0, at, cx.budget())?;
    put.put_whole(item, at)
  }

  fn join(
    self,
    more: Self,
    at: usize,
    _: F::Record<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    unite_maps(self, more, at, cx)
  }
}

impl<F, K, V, KR, VR, S, A> IntoOwnedShape<F, HashMap<K, V, S>> for Vec<(KR, VR), A>
where
  F: Flavor,
  K: Eq + Hash,
  KR: IntoOwnedShape<F, K>,
  VR: IntoOwnedShape<F, V>,
  S: BuildHasher + Default,
  A: Allocator,
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<HashMap<K, V, S>, DecodeError> {
    let mut map = HashMap::with_hasher(S::default());
    let mut put = UniqueMap::new(&mut map, cx);
    put.reserve(self.len(), 0, cx.budget())?;
    for (key, value) in self {
      let key = key.to_owned_shape(cx)?;
      if put.refuses(&key) {
        return Err(DecodeError::new(DecodeErrorKind::DuplicateKey, 0));
      }
      let value = value.to_owned_shape(cx)?;
      put.put_whole((key, value), 0)?;
    }
    Ok(map)
  }
}

/// Borrows as a list of entries. Iteration order when encoding is arbitrary; use a keyed hasher
/// when decoding untrusted input.
impl<F, K, V, S> Shape<F> for HashMap<K, V, S>
where
  F: Flavor,
  K: Shape<F> + Selectable<Null = Never> + Eq + Hash,
  V: Shape<F>,
  S: BuildHasher + Default,
  <K as Encodable<F>>::Element: KeyMarker,
{
  type Ref<'a>
    = Vec<(K::Ref<'a>, V::Ref<'a>)>
  where
    Self: 'a;
  type PartialRef<'a>
    = Vec<(K::Ref<'a>, V::PartialRef<'a>)>
  where
    Self: 'a;
  type PartialRefValue<'a>
    = Vec<(K::Ref<'a>, V::PartialRef<'a>)>
  where
    Self: 'a;
  vec_lists!(Global);
  one_form!(F, Global);

  fn decode_ref<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a,
  {
    let mut entries = Vec::new();
    let mut sink = Pairs::new(
      K::decode_ref_element,
      V::null_ref,
      V::decode_ref_element,
      &mut entries,
    );
    F::read_map::<<K as Encodable<F>>::Element, <V as Encodable<F>>::Element, _, _>(
      r, &mut sink, cx,
    )?;
    Ok(entries)
  }

  fn decode_partial_ref<'a>(
    r: &mut F::Reader<'a>,
    sel: &V::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRefValue<'a>, DecodeError>
  where
    Self: 'a,
  {
    let mut entries = Vec::new();
    let value =
      |r: &mut F::Reader<'a>, cx: &mut DecodeCx<'_, F>| V::decode_partial_ref_element(r, sel, cx);
    let mut sink = Pairs::new(
      K::decode_ref_element,
      V::null_partial_ref,
      value,
      &mut entries,
    );
    F::read_map::<<K as Encodable<F>>::Element, <V as Encodable<F>>::Element, _, _>(
      r, &mut sink, cx,
    )?;
    Ok(entries)
  }
}

impl<T: Selectable<Selector = (), Null = Never>, S> Selectable for HashSet<T, S> {
  type Selector = ();
  type Null = Never;
}

impl<T, S> OwnedShape for HashSet<T, S>
where
  T: OwnedShape<Partial = T> + Selectable<Selector = (), Null = Never> + Eq + Hash,
{
  type Partial = Self;
  type PartialValue = Self;
}

impl<T, S> Complete for HashSet<T, S>
where
  T: OwnedShape<Partial = T> + Selectable<Selector = (), Null = Never> + Eq + Hash,
{
  fn into_partial(self, _: &mut Budget) -> Result<Self, CompleteError> {
    Ok(self)
  }

  fn into_partial_value(self, _: &mut Budget) -> Result<Option<Self>, CompleteError> {
    Ok(Some(self))
  }

  fn complete(partial: Self, _: &mut Budget) -> Result<Self, CompleteError> {
    Ok(partial)
  }

  fn complete_value(partial: Self, _: &mut Budget) -> Result<Self, CompleteError> {
    Ok(partial)
  }
}

impl<T, S> Keep<()> for HashSet<T, S> {
  fn keep(&mut self, _: &()) -> Result<(), Edited> {
    Ok(())
  }
}

impl<F: Flavor, T, S> Encodable<F> for HashSet<T, S>
where
  T: Encodable<F> + Selectable<Selector = (), Null = Never>,
  <T as Encodable<F>>::Element: KeyMarker,
{
  type Value = SetMarker<<T as Encodable<F>>::Element>;
  type Single = SetMarker<<T as Encodable<F>>::Element>;
  type Element = SetMarker<<T as Encodable<F>>::Element>;
  const STREAM_ELEMENT: Option<F::WireType> = <<T as Encodable<F>>::Single as Wire<F>>::WIRE_TYPE;
}

impl<T, S> EachRef<T> for HashSet<T, S> {
  #[inline]
  fn each<X>(&self, f: impl FnMut(&T) -> Result<(), X>) -> Result<(), X> {
    self.iter().try_for_each(f)
  }
}

/// Puts elements into a hash set, charging and reserving fallibly before each allocation.
struct UniqueSet<'s, T, S> {
  set: &'s mut HashSet<T, S>,
  refuse: bool,
}

impl<'s, T, S> UniqueSet<'s, T, S> {
  fn new<F: Flavor>(set: &'s mut HashSet<T, S>, cx: &DecodeCx<'_, F>) -> Self {
    Self {
      set,
      refuse: cx.has(Flags::ERR_ON_DUPLICATED_KEYS),
    }
  }
}

impl<T: Eq + Hash, S: BuildHasher> UniqueSet<'_, T, S> {
  #[inline]
  fn refuses(&self, item: &T) -> bool {
    self.refuse && self.set.contains(item)
  }
}

impl<T: Eq + Hash, S: BuildHasher> Put<T> for UniqueSet<'_, T, S> {
  #[inline]
  fn reserve<A>(&mut self, n: usize, at: usize, budget: &mut Budget<A>) -> Result<(), DecodeError> {
    if n == 0 {
      return Ok(());
    }
    let bytes =
      table::memory::<(T, ())>(n).ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
    budget.charge_elements(1, bytes, at)?;
    self
      .set
      .try_reserve(n)
      .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))
  }

  #[inline]
  fn room_for<A>(
    &mut self,
    item: &T,
    at: usize,
    budget: &mut Budget<A>,
  ) -> Result<(), DecodeError> {
    if self.set.len() < self.set.capacity() || self.set.contains(item) {
      return Ok(());
    }
    let growth = table::growth::<(T, ())>(self.set.capacity(), self.set.len())
      .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
    budget.charge_elements(1, growth, at)?;
    self
      .set
      .try_reserve(1)
      .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))
  }

  #[inline]
  fn put(&mut self, item: T, at: usize) -> Result<(), DecodeError> {
    if self.set.len() == self.set.capacity() && !self.set.contains(&item) {
      return Err(DecodeError::new(DecodeErrorKind::LengthMismatch, at));
    }
    if self.set.insert(item) || !self.refuse {
      Ok(())
    } else {
      Err(DecodeError::new(DecodeErrorKind::DuplicateElement, at))
    }
  }
}

/// Puts the elements of `more` into `set`. Each error stands at `at`.
fn unite_sets<F: Flavor, T: Eq + Hash, S: BuildHasher>(
  mut set: HashSet<T, S>,
  more: HashSet<T, S>,
  at: usize,
  cx: &mut DecodeCx<'_, F>,
) -> Result<HashSet<T, S>, DecodeError> {
  if more.is_empty() {
    return Ok(set);
  }
  if set.is_empty() {
    return Ok(more);
  }
  let refuse = cx.has(Flags::ERR_ON_DUPLICATED_KEYS);
  let mut added = 0_usize;
  for item in &more {
    if set.contains(item) {
      if refuse {
        return Err(DecodeError::new(DecodeErrorKind::DuplicateElement, at));
      }
    } else {
      added += 1;
    }
  }
  if added > 0 {
    let target = set
      .len()
      .checked_add(added)
      .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
    if target > set.capacity() {
      let paid_a = table::memory::<(T, ())>(set.capacity()).unwrap_or(usize::MAX);
      let paid_b = table::memory::<(T, ())>(more.capacity()).unwrap_or(usize::MAX);
      let needed = table::memory::<(T, ())>(target)
        .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
      let extra = needed.saturating_sub(paid_a).saturating_sub(paid_b);
      cx.budget().charge_elements(1, extra, at)?;
      set
        .try_reserve(added)
        .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))?;
    }
  }
  for item in more {
    set.insert(item);
  }
  Ok(set)
}

/// Decodes a hash set under [`Global`]. Iteration order is arbitrary; use a keyed hasher for
/// untrusted input.
impl<'de, F, M, T, S> Decode<'de, F, SetMarker<M>> for HashSet<T, S>
where
  F: Flavor,
  M: Wire<F>,
  T: Decode<'de, F, M> + Eq + Hash,
  S: BuildHasher + Default,
{
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    let mut set = HashSet::with_hasher(S::default());
    let put = UniqueSet::new(&mut set, cx);
    F::read_list::<M, _, _>(r, &mut Each::new(T::null, T::decode, put), cx)?;
    Ok(set)
  }

  fn merge(self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    let at = F::offset(r);
    let more = <Self as Decode<'de, F, SetMarker<M>>>::decode(r, cx)?;
    unite_sets(self, more, at, cx)
  }
}

impl<'de, F, M, T, S> PartialDecode<'de, F, SetMarker<M>> for HashSet<T, S>
where
  F: Flavor,
  M: Wire<F>,
  T: Decode<'de, F, M> + Eq + Hash,
  S: BuildHasher + Default,
{
  fn partial_decode(
    r: &mut F::Reader<'de>,
    _: &(),
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    <Self as Decode<'de, F, SetMarker<M>>>::decode(r, cx)
  }

  fn partial_merge(
    self,
    r: &mut F::Reader<'de>,
    _: &(),
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    <Self as Decode<'de, F, SetMarker<M>>>::merge(self, r, cx)
  }
}

impl<'a, F: Flavor, T: Eq + Hash, S: BuildHasher + Default> Grow<'a, F, T> for HashSet<T, S> {
  fn grow(
    container: &mut Option<Self>,
    item: T,
    at: usize,
    _: F::Record<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError> {
    let set = container.get_or_insert_with(|| HashSet::with_hasher(S::default()));
    let mut put = UniqueSet::new(set, cx);
    if put.refuses(&item) {
      return Err(DecodeError::new(DecodeErrorKind::DuplicateElement, at));
    }
    put.room_for(&item, at, cx.budget())?;
    put.put(item, at)
  }

  fn join(
    self,
    more: Self,
    at: usize,
    _: F::Record<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    unite_sets(self, more, at, cx)
  }
}

impl<F, T, S, L> IntoOwnedShape<F, HashSet<T, S>> for L
where
  F: Flavor,
  T: Eq + Hash,
  S: BuildHasher + Default,
  L: IntoOwnedList<F, T>,
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<HashSet<T, S>, DecodeError> {
    let count = <L as IntoOwnedList<F, T>>::len(self);
    let mut set = HashSet::with_hasher(S::default());
    let mut put = UniqueSet::new(&mut set, cx);
    put.reserve(count, 0, cx.budget())?;
    <L as IntoOwnedList<F, T>>::each_owned(self, cx, |item| put.put(item, 0))?;
    Ok(set)
  }
}

/// Borrows as a list does. Iteration order when encoding is arbitrary; use a keyed hasher when
/// decoding untrusted input.
impl<F: Flavor, T, S> Shape<F> for HashSet<T, S>
where
  T: Shape<F> + OwnedShape<Partial = T> + Selectable<Selector = (), Null = Never> + Eq + Hash,
  S: BuildHasher + Default,
  <T as Encodable<F>>::Element: KeyMarker,
{
  type Ref<'a>
    = T::ListRef<'a>
  where
    Self: 'a;
  type PartialRef<'a>
    = T::PartialListRef<'a>
  where
    Self: 'a;
  type PartialRefValue<'a>
    = T::PartialListRef<'a>
  where
    Self: 'a;
  vec_lists!(Global);
  one_form!(F, Global);

  fn decode_ref<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a,
  {
    <T::ListRef<'a> as ReadList<'a, F, <T as Encodable<F>>::Element, T::Ref<'a>>>::read(
      r,
      T::null_ref,
      T::decode_ref_element,
      cx,
    )
  }

  fn decode_partial_ref<'a>(
    r: &mut F::Reader<'a>,
    _: &(),
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRefValue<'a>, DecodeError>
  where
    Self: 'a,
  {
    <T::PartialListRef<'a> as ReadList<'a, F, <T as Encodable<F>>::Element, T::PartialRef<'a>>>::read(
      r,
      T::null_partial_ref,
      |r, cx| T::decode_partial_ref_element(r, &(), cx),
      cx,
    )
  }
}
