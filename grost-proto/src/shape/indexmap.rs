//! Insertion-ordered hash maps and sets (`indexmap::IndexMap` and `indexmap::IndexSet`), behind
//! feature `indexmap_2`.
//!
//! Both keep their hasher type `S`, preserve entry insertion order, and take memory from
//! [`Global`](crate::alloc::Global) alone. When decoding untrusted input, use a keyed hasher (the
//! default `RandomState` under `std` is one) so key lookups stay linear.

use core::hash::Hash;

use indexmap_2::{IndexMap, IndexSet};

use crate::{
  codec::{EachEntry, EachRef, Encode, PartialEncode, Select, Whole},
  context::{SizeCx, WriteCx},
  error::{Edited, EncodeError},
  flavor::Flavor,
  marker::{KeyMarker, MapMarker, SetMarker, Wire},
  shape::{Encodable, Keep, Never, OwnedShape, Selectable},
};

impl<F, KM, VM, K, V, S> Encode<F, MapMarker<KM, VM>> for IndexMap<K, V, S>
where
  F: Flavor,
  KM: Wire<F>,
  VM: Wire<F>,
  K: Encode<F, KM>,
  V: Encode<F, VM>,
{
  fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    F::map_len::<KM, VM, K, V, _, _>(self.iter(), &Whole, cx)
  }

  fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    F::write_map::<KM, VM, K, V, _, _>(self.iter(), &Whole, out, cx)
  }
}

impl<F, KM, VM, K, V, S> PartialEncode<F, MapMarker<KM, VM>> for IndexMap<K, V, S>
where
  F: Flavor,
  KM: Wire<F>,
  VM: Wire<F>,
  K: Encode<F, KM>,
  V: PartialEncode<F, VM>,
{
  fn partial_encoded_len(&self, sel: &VM::Selector, cx: &mut SizeCx<'_, F>) -> usize {
    F::map_len::<KM, VM, K, V, _, _>(self.iter(), &Select(sel), cx)
  }

  fn partial_encode(
    &self,
    sel: &VM::Selector,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    F::write_map::<KM, VM, K, V, _, _>(self.iter(), &Select(sel), out, cx)
  }
}

impl<K, V, S> EachEntry<K, V> for IndexMap<K, V, S> {
  #[inline]
  fn each<X>(&self, mut f: impl FnMut(&K, &V) -> Result<(), X>) -> Result<(), X> {
    self.iter().try_for_each(|(key, value)| f(key, value))
  }
}

impl<K: Selectable<Null = Never>, V: Selectable, S> Selectable for IndexMap<K, V, S> {
  type Selector = V::Selector;
  type Null = Never;
}

impl<K: OwnedShape + Selectable<Null = Never> + Eq + Hash, V: OwnedShape, S> OwnedShape
  for IndexMap<K, V, S>
{
  type Partial = IndexMap<K, V::Partial, S>;
  type PartialValue = IndexMap<K, V::Partial, S>;
}

impl<Sel, K, V: Keep<Sel>, S> Keep<Sel> for IndexMap<K, V, S> {
  fn keep(&mut self, sel: &Sel) -> Result<(), Edited> {
    self.values_mut().try_for_each(|value| value.keep(sel))
  }
}

impl<F, K, V, S> Encodable<F> for IndexMap<K, V, S>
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

impl<F: Flavor, M: Wire<F>, T: Encode<F, M>, S> Encode<F, SetMarker<M>> for IndexSet<T, S> {
  fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    F::list_len::<M, T, _, _>(self.iter(), &Whole, cx)
  }

  fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    F::write_list::<M, T, _, _>(self.iter(), &Whole, out, cx)
  }
}

impl<F: Flavor, M: Wire<F>, T: Encode<F, M>, S> PartialEncode<F, SetMarker<M>> for IndexSet<T, S> {
  fn partial_encoded_len(&self, _: &(), cx: &mut SizeCx<'_, F>) -> usize {
    <Self as Encode<F, SetMarker<M>>>::encoded_len(self, cx)
  }

  fn partial_encode(
    &self,
    _: &(),
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    <Self as Encode<F, SetMarker<M>>>::encode(self, out, cx)
  }
}

impl<T: Selectable<Selector = (), Null = Never>, S> Selectable for IndexSet<T, S> {
  type Selector = ();
  type Null = Never;
}

impl<T, S> OwnedShape for IndexSet<T, S>
where
  T: OwnedShape<Partial = T> + Selectable<Selector = (), Null = Never> + Eq + Hash,
{
  type Partial = Self;
  type PartialValue = Self;
}

impl<T, S> Keep<()> for IndexSet<T, S> {
  fn keep(&mut self, _: &()) -> Result<(), Edited> {
    Ok(())
  }
}

impl<F: Flavor, T, S> Encodable<F> for IndexSet<T, S>
where
  T: Encodable<F> + Selectable<Selector = (), Null = Never>,
  <T as Encodable<F>>::Element: KeyMarker,
{
  type Value = SetMarker<<T as Encodable<F>>::Element>;
  type Single = SetMarker<<T as Encodable<F>>::Element>;
  type Element = SetMarker<<T as Encodable<F>>::Element>;
  const STREAM_ELEMENT: Option<F::WireType> = <<T as Encodable<F>>::Single as Wire<F>>::WIRE_TYPE;
}

impl<T, S> EachRef<T> for IndexSet<T, S> {
  #[inline]
  fn each<X>(&self, f: impl FnMut(&T) -> Result<(), X>) -> Result<(), X> {
    self.iter().try_for_each(f)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  use core::hash::{BuildHasher, Hash};
  use std::vec::Vec;

  use indexmap_2::{IndexMap, IndexSet};

  use crate::{
    alloc::{Allocator, Global},
    codec::{Decode, Each, Grow, Pairs, PartialDecode, Put, PutEntry, ReadList},
    context::{DecodeCx, Flags},
    error::{CompleteError, DecodeError, DecodeErrorKind},
    flavor::Flavor,
    limits::Budget,
    marker::{KeyMarker, MapMarker, SetMarker, Wire},
    shape::{
      Complete, Encodable, IntoOwnedList, IntoOwnedShape, Never, OwnedShape, Selectable, Shape,
      list::{one_form, vec_lists},
      table,
    },
  };

  fn mapped<K: Eq + Hash, V, W, S: BuildHasher + Default>(
    map: IndexMap<K, V, S>,
    budget: &mut Budget,
    mut f: impl FnMut(V, &mut Budget) -> Result<W, CompleteError>,
  ) -> Result<IndexMap<K, W, S>, CompleteError> {
    let count = map.len();
    let old = table::index_memory::<K, V>(count).unwrap_or(usize::MAX);
    let new = table::index_memory::<K, W>(count).ok_or(CompleteError::MemoryLimit)?;
    budget.charge_growth_of(old, new)?;
    let mut mapped = IndexMap::with_hasher(S::default());
    mapped
      .try_reserve_exact(count)
      .map_err(|_| CompleteError::OutOfMemory)?;
    for (key, value) in map {
      mapped.insert(key, f(value, budget)?);
    }
    Ok(mapped)
  }

  impl<K, V, S> Complete for IndexMap<K, V, S>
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

  struct UniqueMap<'m, K, V, S> {
    map: &'m mut IndexMap<K, V, S>,
    refuse: bool,
  }

  impl<'m, K, V, S> UniqueMap<'m, K, V, S> {
    fn new<F: Flavor, A>(map: &'m mut IndexMap<K, V, S>, cx: &DecodeCx<'_, F, A>) -> Self {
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
    fn reserve<A>(
      &mut self,
      n: usize,
      at: usize,
      budget: &mut Budget<A>,
    ) -> Result<(), DecodeError> {
      if n == 0 {
        return Ok(());
      }
      let bytes =
        table::index_memory::<K, V>(n).ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
      budget.charge_elements(1, bytes, at)?;
      self
        .map
        .try_reserve_exact(n)
        .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))
    }

    #[inline]
    fn room_for<A>(
      &mut self,
      key: &K,
      at: usize,
      budget: &mut Budget<A>,
    ) -> Result<(), DecodeError> {
      if self.map.len() < self.map.capacity() || self.map.contains_key(key) {
        return Ok(());
      }
      let growth = table::index_growth::<K, V>(self.map.capacity(), self.map.len())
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

  fn unite_maps<F: Flavor, K: Eq + Hash, V, S: BuildHasher>(
    mut map: IndexMap<K, V, S>,
    more: IndexMap<K, V, S>,
    at: usize,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<IndexMap<K, V, S>, DecodeError> {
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
        let paid_a = table::index_memory::<K, V>(map.capacity()).unwrap_or(usize::MAX);
        let paid_b = table::index_memory::<K, V>(more.capacity()).unwrap_or(usize::MAX);
        let needed = table::index_memory::<K, V>(target)
          .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
        let extra = needed.saturating_sub(paid_a).saturating_sub(paid_b);
        cx.budget().charge_elements(1, extra, at)?;
        map
          .try_reserve_exact(added)
          .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))?;
      }
    }
    for (key, value) in more {
      map.insert(key, value);
    }
    Ok(map)
  }

  impl<'de, F, KM, VM, K, V, S> Decode<'de, F, MapMarker<KM, VM>> for IndexMap<K, V, S>
  where
    F: Flavor,
    KM: Wire<F>,
    VM: Wire<F>,
    K: Decode<'de, F, KM> + Eq + Hash,
    V: Decode<'de, F, VM>,
    S: BuildHasher + Default,
  {
    fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
      let mut map = IndexMap::with_hasher(S::default());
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

  impl<'de, F, KM, VM, K, V, S> PartialDecode<'de, F, MapMarker<KM, VM>> for IndexMap<K, V, S>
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
      let mut map = IndexMap::with_hasher(S::default());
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
    for IndexMap<K, V, S>
  {
    fn grow(
      container: &mut Option<Self>,
      item: (K, V),
      at: usize,
      _: F::Record<'a>,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<(), DecodeError> {
      let map = container.get_or_insert_with(|| IndexMap::with_hasher(S::default()));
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

  impl<F, K, V, KR, VR, S, A> IntoOwnedShape<F, IndexMap<K, V, S>> for Vec<(KR, VR), A>
  where
    F: Flavor,
    K: Eq + Hash,
    KR: IntoOwnedShape<F, K>,
    VR: IntoOwnedShape<F, V>,
    S: BuildHasher + Default,
    A: Allocator,
  {
    fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<IndexMap<K, V, S>, DecodeError> {
      let mut map = IndexMap::with_hasher(S::default());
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

  impl<F, K, V, S> Shape<F> for IndexMap<K, V, S>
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

  impl<T, S> Complete for IndexSet<T, S>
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

  struct UniqueSet<'s, T, S> {
    set: &'s mut IndexSet<T, S>,
    refuse: bool,
  }

  impl<'s, T, S> UniqueSet<'s, T, S> {
    fn new<F: Flavor>(set: &'s mut IndexSet<T, S>, cx: &DecodeCx<'_, F>) -> Self {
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
    fn reserve<A>(
      &mut self,
      n: usize,
      at: usize,
      budget: &mut Budget<A>,
    ) -> Result<(), DecodeError> {
      if n == 0 {
        return Ok(());
      }
      let bytes = table::index_memory::<T, ()>(n)
        .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
      budget.charge_elements(1, bytes, at)?;
      self
        .set
        .try_reserve_exact(n)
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
      let growth = table::index_growth::<T, ()>(self.set.capacity(), self.set.len())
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

  fn unite_sets<F: Flavor, T: Eq + Hash, S: BuildHasher>(
    mut set: IndexSet<T, S>,
    more: IndexSet<T, S>,
    at: usize,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<IndexSet<T, S>, DecodeError> {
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
        let paid_a = table::index_memory::<T, ()>(set.capacity()).unwrap_or(usize::MAX);
        let paid_b = table::index_memory::<T, ()>(more.capacity()).unwrap_or(usize::MAX);
        let needed = table::index_memory::<T, ()>(target)
          .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
        let extra = needed.saturating_sub(paid_a).saturating_sub(paid_b);
        cx.budget().charge_elements(1, extra, at)?;
        set
          .try_reserve_exact(added)
          .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))?;
      }
    }
    for item in more {
      set.insert(item);
    }
    Ok(set)
  }

  impl<'de, F, M, T, S> Decode<'de, F, SetMarker<M>> for IndexSet<T, S>
  where
    F: Flavor,
    M: Wire<F>,
    T: Decode<'de, F, M> + Eq + Hash,
    S: BuildHasher + Default,
  {
    fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
      let mut set = IndexSet::with_hasher(S::default());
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

  impl<'de, F, M, T, S> PartialDecode<'de, F, SetMarker<M>> for IndexSet<T, S>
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

  impl<'a, F: Flavor, T: Eq + Hash, S: BuildHasher + Default> Grow<'a, F, T> for IndexSet<T, S> {
    fn grow(
      container: &mut Option<Self>,
      item: T,
      at: usize,
      _: F::Record<'a>,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<(), DecodeError> {
      let set = container.get_or_insert_with(|| IndexSet::with_hasher(S::default()));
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

  impl<F, T, S, L> IntoOwnedShape<F, IndexSet<T, S>> for L
  where
    F: Flavor,
    T: Eq + Hash,
    S: BuildHasher + Default,
    L: IntoOwnedList<F, T>,
  {
    fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<IndexSet<T, S>, DecodeError> {
      let count = <L as IntoOwnedList<F, T>>::len(self);
      let mut set = IndexSet::with_hasher(S::default());
      let mut put = UniqueSet::new(&mut set, cx);
      put.reserve(count, 0, cx.budget())?;
      <L as IntoOwnedList<F, T>>::each_owned(self, cx, |item| put.put(item, 0))?;
      Ok(set)
    }
  }

  impl<F: Flavor, T, S> Shape<F> for IndexSet<T, S>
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
}
