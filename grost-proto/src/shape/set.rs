use std::{collections::BTreeSet, vec::Vec};

use crate::{
  alloc::{Allocator, Global},
  codec::{Decode, Each, EachRef, Grow, PartialDecode, Put, ReadList},
  context::{DecodeCx, Flags},
  error::{CompleteError, DecodeError, DecodeErrorKind, Edited},
  flavor::Flavor,
  limits::Budget,
  marker::{KeyMarker, SetMarker, Wire},
  shape::{
    Complete, Encodable, IntoOwnedList, IntoOwnedShape, Keep, Never, OwnedShape, Selectable, Shape,
    list::{add, one_form, vec_lists},
    tree,
  },
};

/// What is written as a set: as a list, but whole or not at all. The type needs `iter`. `$alloc` is
/// the parameter for its allocator, with a comma in front, where it has one.
macro_rules! written_set {
  ([$($alloc:tt)*] $ty:ty) => {
    impl<
      F: $crate::flavor::Flavor,
      M: $crate::marker::Wire<F>,
      T: $crate::codec::Encode<F, M> $($alloc)*
    > $crate::codec::Encode<F, $crate::marker::SetMarker<M>> for $ty
    {
      fn encoded_len(&self, cx: &mut $crate::context::SizeCx<'_, F>) -> usize {
        F::list_len::<M, T, _, _>(self.iter(), &$crate::codec::Whole, cx)
      }

      fn encode(
        &self,
        out: &mut F::Writer<'_>,
        cx: &mut $crate::context::WriteCx<'_, F>,
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        F::write_list::<M, T, _, _>(self.iter(), &$crate::codec::Whole, out, cx)
      }
    }

    impl<
      F: $crate::flavor::Flavor,
      M: $crate::marker::Wire<F>,
      T: $crate::codec::Encode<F, M> $($alloc)*
    > $crate::codec::PartialEncode<F, $crate::marker::SetMarker<M>> for $ty
    {
      fn partial_encoded_len(
        &self,
        _: &(),
        cx: &mut $crate::context::SizeCx<'_, F>,
      ) -> usize {
        <Self as $crate::codec::Encode<F, $crate::marker::SetMarker<M>>>::encoded_len(self, cx)
      }

      fn partial_encode(
        &self,
        _: &(),
        out: &mut F::Writer<'_>,
        cx: &mut $crate::context::WriteCx<'_, F>,
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        <Self as $crate::codec::Encode<F, $crate::marker::SetMarker<M>>>::encode(self, out, cx)
      }
    }
  };
}
#[cfg(feature = "std")]
pub(crate) use written_set;
written_set!([, A: Allocator] Vec<T, A>);
written_set!([] BTreeSet<T>);

/// A borrowed set. It keeps what comes twice, because to look for it would need memory.
impl<'de, F, M, T, A> Decode<'de, F, SetMarker<M>, A> for Vec<T, A>
where
  F: Flavor,
  M: Wire<F>,
  T: Decode<'de, F, M, A>,
  A: Allocator + Clone,
{
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError> {
    <Self as ReadList<'de, F, M, T, A>>::read(r, T::null, T::decode, cx)
  }

  fn merge(self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError> {
    let at = F::offset(r);
    let more = <Self as Decode<'de, F, SetMarker<M>, A>>::decode(r, cx)?;
    add(self, more, at, cx.budget())
  }
}

impl<'de, F, M, T, A> PartialDecode<'de, F, SetMarker<M>, A> for Vec<T, A>
where
  F: Flavor,
  M: Wire<F>,
  T: Decode<'de, F, M, A>,
  A: Allocator + Clone,
{
  fn partial_decode(
    r: &mut F::Reader<'de>,
    _: &(),
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError> {
    <Self as Decode<'de, F, SetMarker<M>, A>>::decode(r, cx)
  }

  fn partial_merge(
    self,
    r: &mut F::Reader<'de>,
    _: &(),
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError> {
    <Self as Decode<'de, F, SetMarker<M>, A>>::merge(self, r, cx)
  }
}

impl<T: Selectable<Selector = (), Null = Never>> Selectable for BTreeSet<T> {
  type Selector = ();
  type Null = Never;
}

/// A set is there or it is not, so its partial shapes are itself.
impl<T> OwnedShape for BTreeSet<T>
where
  T: OwnedShape<Partial = T> + Selectable<Selector = (), Null = Never> + Ord,
{
  type Partial = Self;
  type PartialValue = Self;
}

impl<T> Complete for BTreeSet<T>
where
  T: OwnedShape<Partial = T> + Selectable<Selector = (), Null = Never> + Ord,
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

impl<T> Keep<()> for BTreeSet<T> {
  fn keep(&mut self, _: &()) -> Result<(), Edited> {
    Ok(())
  }
}

impl<F: Flavor, T> Encodable<F> for BTreeSet<T>
where
  T: Encodable<F> + Selectable<Selector = (), Null = Never>,
  <T as Encodable<F>>::Element: KeyMarker,
{
  type Value = SetMarker<<T as Encodable<F>>::Element>;
  type Single = SetMarker<<T as Encodable<F>>::Element>;
  type Element = SetMarker<<T as Encodable<F>>::Element>;
  const STREAM_ELEMENT: Option<F::WireType> = <<T as Encodable<F>>::Single as Wire<F>>::WIRE_TYPE;
}

impl<T> EachRef<T> for BTreeSet<T> {
  #[inline]
  fn each<X>(&self, f: impl FnMut(&T) -> Result<(), X>) -> Result<(), X> {
    self.iter().try_for_each(f)
  }
}

/// Puts elements into a set, and refuses one that comes twice, where `refuse` says so.
struct Unique<'s, T> {
  set: &'s mut BTreeSet<T>,
  refuse: bool,
}

impl<'s, T> Unique<'s, T> {
  fn new<F: Flavor>(set: &'s mut BTreeSet<T>, cx: &DecodeCx<'_, F>) -> Self {
    Self {
      set,
      refuse: cx.has(Flags::ERR_ON_DUPLICATED_KEYS),
    }
  }
}

impl<T: Ord> Put<T> for Unique<'_, T> {
  /// A tree makes its nodes as they are needed, and all of them are paid for here.
  #[inline]
  fn reserve<A>(&mut self, n: usize, at: usize, budget: &mut Budget<A>) -> Result<(), DecodeError> {
    budget.charge_elements(1, tree::memory::<T, ()>(n), at)
  }

  /// Most elements find room in a node that is there. One that comes again takes none.
  #[inline]
  fn room_for<A>(
    &mut self,
    item: &T,
    at: usize,
    budget: &mut Budget<A>,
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

impl<'de, F: Flavor, M: Wire<F>, T: Decode<'de, F, M> + Ord> Decode<'de, F, SetMarker<M>>
  for BTreeSet<T>
{
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    let mut set = BTreeSet::new();
    let put = Unique::new(&mut set, cx);
    F::read_list::<M, _, _>(r, &mut Each::new(T::null, T::decode, put), cx)?;
    Ok(set)
  }

  fn merge(self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    let at = F::offset(r);
    let more = <Self as Decode<'de, F, SetMarker<M>>>::decode(r, cx)?;
    unite(self, more, at, cx)
  }
}

impl<'de, F: Flavor, M: Wire<F>, T: Decode<'de, F, M> + Ord> PartialDecode<'de, F, SetMarker<M>>
  for BTreeSet<T>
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

/// Puts the elements of `more` into `set`. Each error stands at `at`.
fn unite<F: Flavor, T: Ord>(
  mut set: BTreeSet<T>,
  more: BTreeSet<T>,
  at: usize,
  cx: &mut DecodeCx<'_, F>,
) -> Result<BTreeSet<T>, DecodeError> {
  // The nodes of each are paid for, and the two together can need more.
  let (a, b) = (set.len(), more.len());
  let extra = tree::memory::<T, ()>(a + b)
    .saturating_sub(tree::memory::<T, ()>(a))
    .saturating_sub(tree::memory::<T, ()>(b));
  cx.budget().charge_elements(1, extra, at)?;
  // One by one, and not by `append`, which walks all of `set` each time.
  let mut put = Unique::new(&mut set, cx);
  more.into_iter().try_for_each(|item| put.put(item, at))?;
  Ok(set)
}

impl<'a, F: Flavor, T: Ord> Grow<'a, F, T> for BTreeSet<T> {
  fn grow(
    container: &mut Option<Self>,
    item: T,
    at: usize,
    _: F::Record<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError> {
    let mut put = Unique::new(container.get_or_insert_default(), cx);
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
    unite(self, more, at, cx)
  }
}

/// From any borrowed list of elements that become `T`. A repeat is refused at the offset 0, because a
/// conversion reads no input.
impl<F: Flavor, T: Ord, L: IntoOwnedList<F, T>> IntoOwnedShape<F, BTreeSet<T>> for L {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<BTreeSet<T>, DecodeError> {
    let count = <L as IntoOwnedList<F, T>>::len(self);
    cx.charge_copy(1, tree::memory::<T, ()>(count))?;
    let mut set = BTreeSet::new();
    let mut put = Unique::new(&mut set, cx);
    <L as IntoOwnedList<F, T>>::each_owned(self, cx, |item| put.put(item, 0))?;
    Ok(set)
  }
}

/// It borrows as a list does.
impl<F: Flavor, T> Shape<F> for BTreeSet<T>
where
  T: Shape<F> + OwnedShape<Partial = T> + Selectable<Selector = (), Null = Never> + Ord,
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
