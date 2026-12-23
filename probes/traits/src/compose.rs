//! The impls that are generic over the flavor: pointers forward, `Option` and the containers ask
//! the flavor for its layout. A second flavor adds none of these.
use crate::grost::*;
use core::marker::PhantomData;
use std::{
  collections::{BTreeMap, BTreeSet},
  rc::Rc,
  sync::Arc,
};
use vitrina::Sequence;

// --- pointers
macro_rules! forward_encode { ($($ty:ty),*) => {$(
  impl<F: Flavor, M: Wire<F>, T: Encode<F, M> + ?Sized> Encode<F, M> for $ty {
    fn present(&self) -> bool { (**self).present() }
    fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize { (**self).encoded_len(cx) }
    fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> { (**self).encode(out, cx) }
  }
  impl<F: Flavor, M: Wire<F>, T: PartialEncode<F, M> + ?Sized> PartialEncode<F, M> for $ty {
    fn partial_encoded_len(&self, sel: &M::Selector, cx: &mut SizeCx<'_, F>) -> usize { (**self).partial_encoded_len(sel, cx) }
    fn partial_encode(&self, sel: &M::Selector, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
      (**self).partial_encode(sel, out, cx)
    }
  }
)*} }
forward_encode!(&T, Box<T>, Rc<T>, Arc<T>);
impl<F: Flavor, M: Wire<F>, T: Forward<F, M>> Forward<F, M> for Box<T> {
  fn check(&self, ctx: &F::Context) -> Result<(), EncodeError> {
    (**self).check(ctx)
  }
  fn forward_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    (**self).forward_len(cx)
  }
  fn forward(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    (**self).forward(out, cx)
  }
}
// A borrowed value stands behind a `Box`, whatever pointer its owned form has.
macro_rules! forward_decode { ($($ptr:ident),*) => {$(
  impl<'de, F: Flavor, M: Wire<F>, T: Decode<'de, F, M>> Decode<'de, F, M> for $ptr<T> {
    fn null() -> Option<Self> { T::null().map($ptr::new) }
    fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> { T::decode(r, cx).map($ptr::new) }
  }
  impl<'de, F: Flavor, M: Wire<F>, T: PartialDecode<'de, F, M>> PartialDecode<'de, F, M> for $ptr<T> {
    fn null() -> Option<Self> { T::null().map($ptr::new) }
    fn partial_decode(r: &mut F::Reader<'de>, sel: &M::Selector, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
      T::partial_decode(r, sel, cx).map($ptr::new)
    }
  }
  impl<F: Flavor, T, R: IntoOwnedShape<F, T>> IntoOwnedShape<F, $ptr<T>> for Box<R> {
    fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<$ptr<T>, DecodeError> { (**self).to_owned_shape(cx).map($ptr::new) }
  }
)*} }
forward_decode!(Box, Rc, Arc);

// --- Option, as a nullable element
impl<F: Flavor, M: Wire<F>, T: Encode<F, M>> Encode<F, NullMarker<M>> for Option<T> {
  fn present(&self) -> bool {
    self.is_some()
  }
  fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    match self {
      Some(v) => v.encoded_len(cx),
      None => F::null_len::<M>(),
    }
  }
  fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    match self {
      Some(v) => v.encode(out, cx),
      None => F::write_null::<M>(out),
    }
  }
}
impl<F: Flavor, M: Wire<F>, T: PartialEncode<F, M>> PartialEncode<F, NullMarker<M>> for Option<T> {
  fn partial_encoded_len(&self, sel: &M::Selector, cx: &mut SizeCx<'_, F>) -> usize {
    match self {
      Some(v) => v.partial_encoded_len(sel, cx),
      None => F::null_len::<M>(),
    }
  }
  fn partial_encode(
    &self,
    sel: &M::Selector,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    match self {
      Some(v) => v.partial_encode(sel, out, cx),
      None => F::write_null::<M>(out),
    }
  }
}
impl<F: Flavor, M: Wire<F>, T: Forward<F, M>> Forward<F, NullMarker<M>> for Option<T> {
  fn check(&self, ctx: &F::Context) -> Result<(), EncodeError> {
    self.as_ref().map_or(Ok(()), |v| v.check(ctx))
  }
  fn forward_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    match self {
      Some(v) => v.forward_len(cx),
      None => F::null_len::<M>(),
    }
  }
  fn forward(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    match self {
      Some(v) => v.forward(out, cx),
      None => F::write_null::<M>(out),
    }
  }
}
impl<'de, F: Flavor, M: Wire<F>, T: Decode<'de, F, M>> Decode<'de, F, NullMarker<M>> for Option<T> {
  fn null() -> Option<Self> {
    Some(None)
  }
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    T::decode(r, cx).map(Some)
  }
}
impl<'de, F: Flavor, M: Wire<F>, T: PartialDecode<'de, F, M>> PartialDecode<'de, F, NullMarker<M>>
  for Option<T>
{
  fn null() -> Option<Self> {
    Some(None)
  }
  fn partial_decode(
    r: &mut F::Reader<'de>,
    sel: &M::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    T::partial_decode(r, sel, cx).map(Some)
  }
}
impl<F: Flavor, T, R: IntoOwnedShape<F, T>> IntoOwnedShape<F, Option<T>> for Option<R> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<Option<T>, DecodeError> {
    match self {
      Some(r) => r.to_owned_shape(cx).map(Some),
      None => Ok(None),
    }
  }
}

// --- lists: one line for each container
/// The codecs of a list container, for one of a user's own too, in the user's own crate. The type
/// needs `new` and `iter`, and vitrina's `Sequence`.
#[macro_export]
macro_rules! list_codec { ($ty:ident) => {
  const _: () = {
    use $crate::grost::*;
    impl<F: Flavor, M: Wire<F>, E: Encode<F, M>> Encode<F, ListMarker<M>> for $ty<E> {
      fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize { F::list_len::<M, E, _, _>(self.iter(), &Whole, cx) }
      fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
        F::write_list::<M, E, _, _>(self.iter(), &Whole, out, cx)
      }
    }
    impl<F: Flavor, M: Wire<F>, E: PartialEncode<F, M>> PartialEncode<F, ListMarker<M>> for $ty<E> {
      fn partial_encoded_len(&self, sel: &M::Selector, cx: &mut SizeCx<'_, F>) -> usize { F::list_len::<M, E, _, _>(self.iter(), &Select(sel), cx) }
      fn partial_encode(&self, sel: &M::Selector, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
        F::write_list::<M, E, _, _>(self.iter(), &Select(sel), out, cx)
      }
    }
    impl<F: Flavor, M: Wire<F>, E: Forward<F, M>> Forward<F, ListMarker<M>> for $ty<E> {
      fn check(&self, ctx: &F::Context) -> Result<(), EncodeError> { self.iter().try_for_each(|e| e.check(ctx)) }
      fn forward_len(&self, cx: &mut SizeCx<'_, F>) -> usize { F::list_len::<M, E, _, _>(self.iter(), &Forwarded, cx) }
      fn forward(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
        F::write_list::<M, E, _, _>(self.iter(), &Forwarded, out, cx)
      }
    }
    impl<'de, F: Flavor, M: Wire<F>, E: Decode<'de, F, M>> Decode<'de, F, ListMarker<M>> for $ty<E> {
      fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
        let mut out = $ty::new();
        let mut sink = Each { size: size_of::<E>(), null: E::null, one: |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>| E::decode(r, cx), put: Push(&mut out) };
        F::read_list::<M, _>(r, &mut sink, cx)?;
        Ok(out)
      }
    }
    impl<'de, F: Flavor, M: Wire<F>, E: PartialDecode<'de, F, M>> PartialDecode<'de, F, ListMarker<M>> for $ty<E> {
      fn partial_decode(r: &mut F::Reader<'de>, sel: &M::Selector, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
        let mut out = $ty::new();
        let mut sink = Each { size: size_of::<E>(), null: E::null, one: |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>| E::partial_decode(r, sel, cx), put: Push(&mut out) };
        F::read_list::<M, _>(r, &mut sink, cx)?;
        Ok(out)
      }
    }
  };
} }
list_codec!(Vec);
// A slice is written as a list.
impl<F: Flavor, M: Wire<F>, E: Encode<F, M>> Encode<F, ListMarker<M>> for [E] {
  fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    F::list_len::<M, E, _, _>(self.iter(), &Whole, cx)
  }
  fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    F::write_list::<M, E, _, _>(self.iter(), &Whole, out, cx)
  }
}
impl<F: Flavor, M: Wire<F>, E: PartialEncode<F, M>> PartialEncode<F, ListMarker<M>> for [E] {
  fn partial_encoded_len(&self, sel: &M::Selector, cx: &mut SizeCx<'_, F>) -> usize {
    F::list_len::<M, E, _, _>(self.iter(), &Select(sel), cx)
  }
  fn partial_encode(
    &self,
    sel: &M::Selector,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    F::write_list::<M, E, _, _>(self.iter(), &Select(sel), out, cx)
  }
}
/// From any borrowed list of elements that become `T`: a `Vec` of them, or a view of numbers. It is
/// written over every list type, which this crate alone may do.
impl<F: Flavor, T, L: IntoOwnedList<F, T>> IntoOwnedShape<F, Vec<T>> for L {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<Vec<T>, DecodeError> {
    let n = <L as IntoOwnedList<F, T>>::len(self);
    cx.charge(n, size_of::<T>())?;
    let mut out: Vec<T> = Vec::new();
    Sequence::reserve_exact(&mut out, n);
    <L as IntoOwnedList<F, T>>::each_owned(self, cx, |t| {
      Sequence::push(&mut out, t);
      Ok(())
    })?;
    Ok(out)
  }
}

// --- sets: a list's bytes, whole or not at all
macro_rules! set_encode { ($($ty:ident),*) => {$(
  impl<F: Flavor, M: Wire<F>, E: Encode<F, M>> Encode<F, SetMarker<M>> for $ty<E> {
    fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize { F::list_len::<M, E, _, _>(self.iter(), &Whole, cx) }
    fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
      F::write_list::<M, E, _, _>(self.iter(), &Whole, out, cx)
    }
  }
  impl<F: Flavor, M: Wire<F>, E: Encode<F, M>> PartialEncode<F, SetMarker<M>> for $ty<E> {
    fn partial_encoded_len(&self, _: &bool, cx: &mut SizeCx<'_, F>) -> usize { <Self as Encode<F, SetMarker<M>>>::encoded_len(self, cx) }
    fn partial_encode(&self, _: &bool, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
      <Self as Encode<F, SetMarker<M>>>::encode(self, out, cx)
    }
  }
  impl<F: Flavor, M: Wire<F>, E: Encode<F, M>> Forward<F, SetMarker<M>> for $ty<E> {}
)*} }
set_encode!(Vec, BTreeSet);
struct Unique<'o, T>(&'o mut BTreeSet<T>);
impl<T: Ord> Put<T> for Unique<'_, T> {
  fn reserve(&mut self, _: usize) {}
  fn put(&mut self, item: T) -> Result<(), DecodeError> {
    if self.0.insert(item) {
      Ok(())
    } else {
      Err("duplicate member")
    }
  }
}
impl<'de, F: Flavor, M: Wire<F>, E: Decode<'de, F, M> + Ord> Decode<'de, F, SetMarker<M>>
  for BTreeSet<E>
{
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    let mut out = BTreeSet::new();
    let mut sink = Each {
      size: size_of::<E>(),
      null: E::null,
      one: |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>| E::decode(r, cx),
      put: Unique(&mut out),
    };
    F::read_list::<M, _>(r, &mut sink, cx)?;
    Ok(out)
  }
}
impl<'de, F: Flavor, M: Wire<F>, E: Decode<'de, F, M> + Ord> PartialDecode<'de, F, SetMarker<M>>
  for BTreeSet<E>
{
  fn partial_decode(
    r: &mut F::Reader<'de>,
    _: &bool,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    <Self as Decode<'de, F, SetMarker<M>>>::decode(r, cx)
  }
}
impl<F: Flavor, T: Ord, L: IntoOwnedList<F, T>> IntoOwnedShape<F, BTreeSet<T>> for L {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<BTreeSet<T>, DecodeError> {
    let mut out = BTreeSet::new();
    <L as IntoOwnedList<F, T>>::each_owned(self, cx, |t| Unique(&mut out).put(t))?;
    Ok(out)
  }
}

// --- maps: an owned one, and the borrowed `Vec` of entries
macro_rules! map_codec { ([$($g:tt)*] $ty:ty, |$s:ident| $iter:expr) => {
  impl<F: Flavor, KM: Wire<F>, VM: Wire<F>, $($g)* K: Encode<F, KM>, V: Encode<F, VM>> Encode<F, MapMarker<KM, VM>> for $ty {
    fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize { let $s = self; F::map_len::<KM, VM, K, V, _, _>($iter, &Whole, cx) }
    fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
      let $s = self; F::write_map::<KM, VM, K, V, _, _>($iter, &Whole, out, cx)
    }
  }
  impl<F: Flavor, KM: Wire<F>, VM: Wire<F>, $($g)* K: Encode<F, KM>, V: PartialEncode<F, VM>> PartialEncode<F, MapMarker<KM, VM>> for $ty {
    fn partial_encoded_len(&self, sel: &VM::Selector, cx: &mut SizeCx<'_, F>) -> usize {
      let $s = self; F::map_len::<KM, VM, K, V, _, _>($iter, &Select(sel), cx)
    }
    fn partial_encode(&self, sel: &VM::Selector, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
      let $s = self; F::write_map::<KM, VM, K, V, _, _>($iter, &Select(sel), out, cx)
    }
  }
  impl<F: Flavor, KM: Wire<F>, VM: Wire<F>, $($g)* K: Encode<F, KM>, V: Forward<F, VM>> Forward<F, MapMarker<KM, VM>> for $ty {
    fn check(&self, ctx: &F::Context) -> Result<(), EncodeError> { let $s = self; $iter.try_for_each(|(_, v)| v.check(ctx)) }
    fn forward_len(&self, cx: &mut SizeCx<'_, F>) -> usize { let $s = self; F::map_len::<KM, VM, K, V, _, _>($iter, &Forwarded, cx) }
    fn forward(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
      let $s = self; F::write_map::<KM, VM, K, V, _, _>($iter, &Forwarded, out, cx)
    }
  }
} }
map_codec!([] BTreeMap<K, V>, |s| s.iter());
map_codec!([] Vec<(K, V)>, |s| s.iter().map(|e| (&e.0, &e.1)));
impl<'de, F: Flavor, KM: Wire<F>, VM: Wire<F>, K: Decode<'de, F, KM> + Ord, V: Decode<'de, F, VM>>
  Decode<'de, F, MapMarker<KM, VM>> for BTreeMap<K, V>
{
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    let mut out = BTreeMap::new();
    let mut sink = Pairs {
      key: None,
      v: PhantomData,
      vn: V::null,
      kd: |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>| K::decode(r, cx),
      vd: |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>| V::decode(r, cx),
      put: |k, v| {
        if out.insert(k, v).is_some() {
          Err("duplicate key")
        } else {
          Ok(())
        }
      },
    };
    F::read_map::<KM, VM, _>(r, &mut sink, cx)?;
    Ok(out)
  }
}
impl<
  'de,
  F: Flavor,
  KM: Wire<F>,
  VM: Wire<F>,
  K: Decode<'de, F, KM> + Ord,
  V: PartialDecode<'de, F, VM>,
> PartialDecode<'de, F, MapMarker<KM, VM>> for BTreeMap<K, V>
{
  fn partial_decode(
    r: &mut F::Reader<'de>,
    sel: &VM::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    let mut out = BTreeMap::new();
    let mut sink = Pairs {
      key: None,
      v: PhantomData,
      vn: V::null,
      kd: |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>| K::decode(r, cx),
      vd: |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>| V::partial_decode(r, sel, cx),
      put: |k, v| {
        if out.insert(k, v).is_some() {
          Err("duplicate key")
        } else {
          Ok(())
        }
      },
    };
    F::read_map::<KM, VM, _>(r, &mut sink, cx)?;
    Ok(out)
  }
}
impl<F: Flavor, K: Ord, V, KR: IntoOwnedShape<F, K>, VR: IntoOwnedShape<F, V>>
  IntoOwnedShape<F, BTreeMap<K, V>> for Vec<(KR, VR)>
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<BTreeMap<K, V>, DecodeError> {
    let mut out = BTreeMap::new();
    for (k, v) in self {
      if out
        .insert(k.to_owned_shape(cx)?, v.to_owned_shape(cx)?)
        .is_some()
      {
        return Err("duplicate key");
      }
    }
    Ok(out)
  }
}
