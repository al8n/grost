use std::{collections::BTreeMap, vec::Vec};

use crate::{
  alloc::{Allocator, Global},
  codec::{Decode, EachEntry, Grow, Pairs, PartialDecode, PutEntry},
  context::{DecodeCx, Flags},
  error::{CompleteError, DecodeError, DecodeErrorKind, Edited},
  flavor::Flavor,
  limits::Budget,
  marker::{KeyMarker, MapMarker, Wire},
  shape::{
    Complete, Encodable, IntoOwnedShape, Keep, Never, OwnedShape, Selectable, Shape,
    list::{add, one_form, push, vec_lists},
    tree,
  },
};

/// What is written as a map. `$iter` gives a reference to each key and one to its value. `$alloc`
/// is the parameter for its allocator, with a comma in front, where it has one.
macro_rules! written_map {
  ([$($alloc:tt)*] $ty:ty, |$map:ident| $iter:expr) => {
    impl<F, KM, VM, K, V $($alloc)*> $crate::codec::Encode<F, $crate::marker::MapMarker<KM, VM>>
      for $ty
    where
      F: $crate::flavor::Flavor,
      KM: $crate::marker::Wire<F>,
      VM: $crate::marker::Wire<F>,
      K: $crate::codec::Encode<F, KM>,
      V: $crate::codec::Encode<F, VM>,
    {
      fn encoded_len(&self, cx: &mut $crate::context::SizeCx<'_, F>) -> usize {
        let $map = self;
        F::map_len::<KM, VM, K, V, _, _>($iter, &$crate::codec::Whole, cx)
      }

      fn encode(
        &self,
        out: &mut F::Writer<'_>,
        cx: &mut $crate::context::WriteCx<'_, F>,
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        let $map = self;
        F::write_map::<KM, VM, K, V, _, _>($iter, &$crate::codec::Whole, out, cx)
      }
    }

    impl<F, KM, VM, K, V $($alloc)*>
      $crate::codec::PartialEncode<F, $crate::marker::MapMarker<KM, VM>> for $ty
    where
      F: $crate::flavor::Flavor,
      KM: $crate::marker::Wire<F>,
      VM: $crate::marker::Wire<F>,
      K: $crate::codec::Encode<F, KM>,
      V: $crate::codec::PartialEncode<F, VM>,
    {
      fn partial_encoded_len(
        &self,
        sel: &VM::Selector,
        cx: &mut $crate::context::SizeCx<'_, F>,
      ) -> usize {
        let $map = self;
        F::map_len::<KM, VM, K, V, _, _>($iter, &$crate::codec::Select(sel), cx)
      }

      fn partial_encode(
        &self,
        sel: &VM::Selector,
        out: &mut F::Writer<'_>,
        cx: &mut $crate::context::WriteCx<'_, F>,
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        let $map = self;
        F::write_map::<KM, VM, K, V, _, _>($iter, &$crate::codec::Select(sel), out, cx)
      }
    }
  };
}
#[cfg(feature = "std")]
pub(crate) use written_map;
written_map!([] BTreeMap<K, V>, |map| map.iter());
written_map!([, A: Allocator] Vec<(K, V), A>, |map| map
  .iter()
  .map(|entry| (&entry.0, &entry.1)));

impl<K, V> EachEntry<K, V> for BTreeMap<K, V> {
  #[inline]
  fn each<X>(&self, mut f: impl FnMut(&K, &V) -> Result<(), X>) -> Result<(), X> {
    self.iter().try_for_each(|(key, value)| f(key, value))
  }
}

impl<K, V> EachEntry<K, V> for [(K, V)] {
  #[inline]
  fn each<X>(&self, mut f: impl FnMut(&K, &V) -> Result<(), X>) -> Result<(), X> {
    self.iter().try_for_each(|(key, value)| f(key, value))
  }
}

/// A borrowed map.
impl<K, V, A: Allocator> EachEntry<K, V> for Vec<(K, V), A> {
  #[inline]
  fn each<X>(&self, f: impl FnMut(&K, &V) -> Result<(), X>) -> Result<(), X> {
    self.as_slice().each(f)
  }
}

impl<K: Selectable<Null = Never>, V: Selectable> Selectable for BTreeMap<K, V> {
  type Selector = V::Selector;
  type Null = Never;
}

/// The keys of a partial map are whole.
impl<K: OwnedShape + Selectable<Null = Never> + Ord, V: OwnedShape> OwnedShape for BTreeMap<K, V> {
  type Partial = BTreeMap<K, V::Partial>;
  type PartialValue = BTreeMap<K, V::Partial>;
}

/// The entries of `map`, each value made into another one by `f`. What the new nodes take more than
/// the old ones did is paid for first.
fn mapped<K: Ord, V, W>(
  map: BTreeMap<K, V>,
  budget: &mut Budget,
  mut f: impl FnMut(V, &mut Budget) -> Result<W, CompleteError>,
) -> Result<BTreeMap<K, W>, CompleteError> {
  let count = map.len();
  budget.charge_growth_of(tree::memory::<K, V>(count), tree::memory::<K, W>(count))?;
  // `collect` would gather all entries in a vector first, for which nobody has paid.
  let mut mapped = BTreeMap::new();
  for (key, value) in map {
    mapped.insert(key, f(value, budget)?);
  }
  Ok(mapped)
}

impl<K: OwnedShape + Selectable<Null = Never> + Ord, V: Complete> Complete for BTreeMap<K, V> {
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

impl<S, K, V: Keep<S>> Keep<S> for BTreeMap<K, V> {
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    self.values_mut().try_for_each(|value| value.keep(sel))
  }
}

/// An entry of a borrowed map.
impl<S, K, V: Keep<S>> Keep<S> for (K, V) {
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    self.1.keep(sel)
  }
}

impl<F, K, V> Encodable<F> for BTreeMap<K, V>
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

/// A borrowed map. It keeps what comes twice, because to look for it would need memory.
impl<K, V, A: Allocator> PutEntry<K, V> for &mut Vec<(K, V), A> {
  #[inline]
  fn reserve<B>(&mut self, n: usize, at: usize, budget: &mut Budget<B>) -> Result<(), DecodeError> {
    budget.make_exact_room(self, n, at)
  }

  #[inline]
  fn room_for<B>(&mut self, _: &K, at: usize, budget: &mut Budget<B>) -> Result<(), DecodeError> {
    budget.make_room(self, 1, at)
  }

  #[inline]
  fn refuses(&self, _: &K) -> bool {
    false
  }

  #[inline]
  fn put(&mut self, key: K, value: V, at: usize) -> Result<(), DecodeError> {
    push(self, (key, value), at)
  }
}

/// Puts entries into a map. With `refuse`, a key may not come twice.
struct Unique<'m, K, V> {
  map: &'m mut BTreeMap<K, V>,
  refuse: bool,
}

impl<'m, K, V> Unique<'m, K, V> {
  fn new<F: Flavor, A>(map: &'m mut BTreeMap<K, V>, cx: &DecodeCx<'_, F, A>) -> Self {
    Self {
      map,
      refuse: cx.has(Flags::ERR_ON_DUPLICATED_MAP_KEYS),
    }
  }
}

impl<K: Ord, V> Unique<'_, K, V> {
  /// An entry of which the key and the value are both there, so one walk down the tree does.
  fn put_whole(&mut self, (key, value): (K, V), at: usize) -> Result<(), DecodeError> {
    if self.map.insert(key, value).is_none() || !self.refuse {
      Ok(())
    } else {
      Err(DecodeError::new(DecodeErrorKind::DuplicateKey, at))
    }
  }
}

impl<K: Ord, V> PutEntry<K, V> for Unique<'_, K, V> {
  /// A tree makes its nodes as they are needed, and all of them are paid for here.
  #[inline]
  fn reserve<A>(&mut self, n: usize, at: usize, budget: &mut Budget<A>) -> Result<(), DecodeError> {
    budget.charge_elements(1, tree::memory::<K, V>(n), at)
  }

  /// Most entries find room in a node that is there. A key that comes again takes none.
  #[inline]
  fn room_for<A>(&mut self, key: &K, at: usize, budget: &mut Budget<A>) -> Result<(), DecodeError> {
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

impl<'de, F, KM, VM, K, V> Decode<'de, F, MapMarker<KM, VM>> for BTreeMap<K, V>
where
  F: Flavor,
  KM: Wire<F>,
  VM: Wire<F>,
  K: Decode<'de, F, KM> + Ord,
  V: Decode<'de, F, VM>,
{
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    let mut map = BTreeMap::new();
    let put = Unique::new(&mut map, cx);
    let mut sink = Pairs::new(K::decode, V::null, V::decode, put);
    F::read_map::<KM, VM, _, _>(r, &mut sink, cx)?;
    Ok(map)
  }

  fn merge(self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    let at = F::offset(r);
    let more = <Self as Decode<'de, F, MapMarker<KM, VM>>>::decode(r, cx)?;
    unite(self, more, at, cx)
  }
}

impl<'de, F, KM, VM, K, V> PartialDecode<'de, F, MapMarker<KM, VM>> for BTreeMap<K, V>
where
  F: Flavor,
  KM: Wire<F>,
  VM: Wire<F>,
  K: Decode<'de, F, KM> + Ord,
  V: PartialDecode<'de, F, VM>,
{
  fn partial_decode(
    r: &mut F::Reader<'de>,
    sel: &VM::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    let mut map = BTreeMap::new();
    let put = Unique::new(&mut map, cx);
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
    unite(self, more, at, cx)
  }
}

impl<'de, F, KM, VM, K, V, A> Decode<'de, F, MapMarker<KM, VM>, A> for Vec<(K, V), A>
where
  F: Flavor,
  KM: Wire<F>,
  VM: Wire<F>,
  K: Decode<'de, F, KM, A>,
  V: Decode<'de, F, VM, A>,
  A: Allocator + Clone,
{
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError> {
    let mut entries = cx.budget().list();
    let mut sink = Pairs::new(K::decode, V::null, V::decode, &mut entries);
    F::read_map::<KM, VM, _, _>(r, &mut sink, cx)?;
    Ok(entries)
  }

  fn merge(self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError> {
    let at = F::offset(r);
    let more = <Self as Decode<'de, F, MapMarker<KM, VM>, A>>::decode(r, cx)?;
    add(self, more, at, cx.budget())
  }
}

impl<'de, F, KM, VM, K, V, A> PartialDecode<'de, F, MapMarker<KM, VM>, A> for Vec<(K, V), A>
where
  F: Flavor,
  KM: Wire<F>,
  VM: Wire<F>,
  K: Decode<'de, F, KM, A>,
  V: PartialDecode<'de, F, VM, A>,
  A: Allocator + Clone,
{
  fn partial_decode(
    r: &mut F::Reader<'de>,
    sel: &VM::Selector,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError> {
    let mut entries = cx.budget().list();
    let value = |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>| V::partial_decode(r, sel, cx);
    let mut sink = Pairs::new(K::decode, V::null, value, &mut entries);
    F::read_map::<KM, VM, _, _>(r, &mut sink, cx)?;
    Ok(entries)
  }

  fn partial_merge(
    self,
    r: &mut F::Reader<'de>,
    sel: &VM::Selector,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError> {
    let at = F::offset(r);
    let more = <Self as PartialDecode<'de, F, MapMarker<KM, VM>, A>>::partial_decode(r, sel, cx)?;
    add(self, more, at, cx.budget())
  }
}

/// Puts the entries of `more` into `map`. Each error stands at `at`.
fn unite<F: Flavor, K: Ord, V>(
  mut map: BTreeMap<K, V>,
  more: BTreeMap<K, V>,
  at: usize,
  cx: &mut DecodeCx<'_, F>,
) -> Result<BTreeMap<K, V>, DecodeError> {
  // The nodes of each are paid for, and the two together can need more.
  let (a, b) = (map.len(), more.len());
  let extra = tree::memory::<K, V>(a + b)
    .saturating_sub(tree::memory::<K, V>(a))
    .saturating_sub(tree::memory::<K, V>(b));
  cx.budget().charge_elements(1, extra, at)?;
  // One by one, and not by `append`, which walks all of `map` each time.
  let mut put = Unique::new(&mut map, cx);
  more
    .into_iter()
    .try_for_each(|entry| put.put_whole(entry, at))?;
  Ok(map)
}

impl<'a, F: Flavor, K: Ord, V> Grow<'a, F, (K, V)> for BTreeMap<K, V> {
  fn grow(
    container: &mut Option<Self>,
    item: (K, V),
    at: usize,
    _: F::Record<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError> {
    let mut put = Unique::new(container.get_or_insert_default(), cx);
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
    unite(self, more, at, cx)
  }
}

/// A repeat is refused at the offset 0, because a conversion reads no input. The list may lie in
/// any allocator, and the tree lies in the default one.
impl<F, K, V, KR, VR, A> IntoOwnedShape<F, BTreeMap<K, V>> for Vec<(KR, VR), A>
where
  F: Flavor,
  K: Ord,
  KR: IntoOwnedShape<F, K>,
  VR: IntoOwnedShape<F, V>,
  A: Allocator,
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<BTreeMap<K, V>, DecodeError> {
    cx.charge_copy(1, tree::memory::<K, V>(self.len()))?;
    let mut map = BTreeMap::new();
    let mut put = Unique::new(&mut map, cx);
    for (key, value) in self {
      put.put_whole((key.to_owned_shape(cx)?, value.to_owned_shape(cx)?), 0)?;
    }
    Ok(map)
  }
}

/// It borrows as a list of entries. A key is read whole, even where a part of the values is wanted.
impl<F, K, V> Shape<F> for BTreeMap<K, V>
where
  F: Flavor,
  K: Shape<F> + Selectable<Null = Never> + Ord,
  V: Shape<F>,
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
