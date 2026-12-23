//! `as = Path`: a transparent view joins the marker, so a foreign type needs no impl of its own.
//! A newtype over a number that speaks for itself is a leaf, with one line.
use crate::grost::*;
use core::marker::PhantomData;

/// Why a proxy takes no value from what stood on the wire.
pub type Rejected = &'static str;
/// A type that speaks for another one: for a foreign type, or for itself.
pub trait Proxy {
  /// What a field holds.
  type For;
  /// What crosses the wire: a type that has codecs.
  type Repr;
  fn to_repr(value: &Self::For) -> Self::Repr;
  fn from_repr(repr: Self::Repr) -> Result<Self::For, Rejected>;
}

/// A value of `T`, written and read as `P` says. It has every encoding that the proxy's `Repr` has.
#[repr(transparent)]
pub struct Via<P, T> {
  _p: PhantomData<fn() -> P>,
  value: T,
}
impl<P, T> Via<P, T> {
  pub const fn new(value: &T) -> &Self {
    // SAFETY: `Via<P, T>` is `#[repr(transparent)]` over `T`: its other field has no size, and an
    // alignment of 1.
    unsafe { &*core::ptr::from_ref(value).cast::<Self>() }
  }
  pub fn into_inner(self) -> T {
    self.value
  }
}
impl<F, M, T, P> Encode<F, M> for Via<P, T>
where
  F: Flavor,
  M: Wire<F>,
  P: Proxy<For = T>,
  P::Repr: Encode<F, M>,
{
  fn present(&self) -> bool {
    P::to_repr(&self.value).present()
  }
  fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    P::to_repr(&self.value).encoded_len(cx)
  }
  fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    P::to_repr(&self.value).encode(out, cx)
  }
}
impl<F, M, T, P> PartialEncode<F, M> for Via<P, T>
where
  F: Flavor,
  M: Wire<F>,
  P: Proxy<For = T>,
  P::Repr: PartialEncode<F, M>,
{
  fn partial_encoded_len(&self, sel: &M::Selector, cx: &mut SizeCx<'_, F>) -> usize {
    P::to_repr(&self.value).partial_encoded_len(sel, cx)
  }
  fn partial_encode(
    &self,
    sel: &M::Selector,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    P::to_repr(&self.value).partial_encode(sel, out, cx)
  }
}
impl<F, M, T, P> Forward<F, M> for Via<P, T>
where
  F: Flavor,
  M: Wire<F>,
  P: Proxy<For = T>,
  P::Repr: Encode<F, M>,
{
}
impl<'de, F, M, T, P> Decode<'de, F, M> for Via<P, T>
where
  F: Flavor,
  M: Wire<F>,
  P: Proxy<For = T>,
  P::Repr: Decode<'de, F, M>,
{
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
    let repr = <P::Repr as Decode<'de, F, M>>::decode(r, cx)?;
    Ok(Via {
      _p: PhantomData,
      value: P::from_repr(repr)?,
    })
  }
}
impl<'de, F, M, T, P> PartialDecode<'de, F, M> for Via<P, T>
where
  F: Flavor,
  M: Wire<F>,
  P: Proxy<For = T>,
  P::Repr: PartialDecode<'de, F, M>,
{
  fn partial_decode(
    r: &mut F::Reader<'de>,
    sel: &M::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    let repr = <P::Repr as PartialDecode<'de, F, M>>::partial_decode(r, sel, cx)?;
    Ok(Via {
      _p: PhantomData,
      value: P::from_repr(repr)?,
    })
  }
}

// A label nested around `as`, such as `list(list(as = UnixMillis))`: the inner list of foreign
// values has no codec of its own, so writers are nested in its place.
/// Writes one value as `P` says.
pub struct ViaItem<P>(PhantomData<fn() -> P>);
impl<P> ViaItem<P> {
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
  fn present(&self, item: &P::For) -> bool {
    P::to_repr(item).present()
  }
  fn len(&self, item: &P::For, cx: &mut SizeCx<'_, F>) -> usize {
    P::to_repr(item).encoded_len(cx)
  }
  fn write(
    &self,
    item: &P::For,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    P::to_repr(item).encode(out, cx)
  }
}
/// Writes a list whose elements `W` writes.
pub struct ListOf<W>(pub W);
impl<F, M, E, W> ItemWriter<F, ListMarker<M>, Vec<E>> for ListOf<W>
where
  F: Flavor,
  M: Wire<F>,
  W: ItemWriter<F, M, E>,
{
  fn present(&self, _: &Vec<E>) -> bool {
    true
  }
  fn len(&self, list: &Vec<E>, cx: &mut SizeCx<'_, F>) -> usize {
    F::list_len::<M, E, W, _>(list.iter(), &self.0, cx)
  }
  fn write(
    &self,
    list: &Vec<E>,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    F::write_list::<M, E, W, _>(list.iter(), &self.0, out, cx)
  }
}

/// Makes a newtype over a number a leaf: `leaf!(UserId: Groto, Json)`.
///
/// The type needs a [`Proxy`](crate::foreign::Proxy) whose `For` is itself and whose `Repr` is a
/// number. The flavors have to be named, because in a user's crate the orphan rule allows these
/// impls for one flavor at a time. The macro knows nothing else about a flavor.
#[macro_export]
macro_rules! leaf {
  (@flavor $ty:ty, $f:ty) => {
    impl<M: $crate::grost::Wire<$f>> $crate::grost::Encode<$f, M> for $ty
    where
      <$ty as $crate::foreign::Proxy>::Repr: $crate::grost::Encode<$f, M>,
    {
      fn encoded_len(&self, cx: &mut $crate::grost::SizeCx<'_, $f>) -> usize {
        let repr = <$ty as $crate::foreign::Proxy>::to_repr(self);
        <<$ty as $crate::foreign::Proxy>::Repr as $crate::grost::Encode<$f, M>>::encoded_len(&repr, cx)
      }
      fn encode(
        &self,
        out: &mut <$f as $crate::grost::Flavor>::Writer<'_>,
        cx: &mut $crate::grost::WriteCx<'_, $f>,
      ) -> Result<(), $crate::grost::EncodeError> {
        let repr = <$ty as $crate::foreign::Proxy>::to_repr(self);
        <<$ty as $crate::foreign::Proxy>::Repr as $crate::grost::Encode<$f, M>>::encode(&repr, out, cx)
      }
    }
    impl<M: $crate::grost::Wire<$f>> $crate::grost::PartialEncode<$f, M> for $ty
    where
      <$ty as $crate::foreign::Proxy>::Repr: $crate::grost::PartialEncode<$f, M>,
    {
      fn partial_encoded_len(
        &self,
        sel: &<M as $crate::grost::Marker>::Selector,
        cx: &mut $crate::grost::SizeCx<'_, $f>,
      ) -> usize {
        let repr = <$ty as $crate::foreign::Proxy>::to_repr(self);
        <<$ty as $crate::foreign::Proxy>::Repr as $crate::grost::PartialEncode<$f, M>>::partial_encoded_len(&repr, sel, cx)
      }
      fn partial_encode(
        &self,
        sel: &<M as $crate::grost::Marker>::Selector,
        out: &mut <$f as $crate::grost::Flavor>::Writer<'_>,
        cx: &mut $crate::grost::WriteCx<'_, $f>,
      ) -> Result<(), $crate::grost::EncodeError> {
        let repr = <$ty as $crate::foreign::Proxy>::to_repr(self);
        <<$ty as $crate::foreign::Proxy>::Repr as $crate::grost::PartialEncode<$f, M>>::partial_encode(&repr, sel, out, cx)
      }
    }
    impl<M: $crate::grost::Wire<$f>> $crate::grost::Forward<$f, M> for $ty where
      <$ty as $crate::foreign::Proxy>::Repr: $crate::grost::Encode<$f, M>
    {
    }
    impl<'de, M: $crate::grost::Wire<$f>> $crate::grost::Decode<'de, $f, M> for $ty
    where
      <$ty as $crate::foreign::Proxy>::Repr: $crate::grost::Decode<'de, $f, M>,
    {
      fn decode(
        r: &mut <$f as $crate::grost::Flavor>::Reader<'de>,
        cx: &mut $crate::grost::DecodeCx<'_, $f>,
      ) -> Result<Self, $crate::grost::DecodeError> {
        let repr = <<$ty as $crate::foreign::Proxy>::Repr as $crate::grost::Decode<'de, $f, M>>::decode(r, cx)?;
        <$ty as $crate::foreign::Proxy>::from_repr(repr)
      }
    }
    impl<'de, M: $crate::grost::Wire<$f>> $crate::grost::PartialDecode<'de, $f, M> for $ty
    where
      <$ty as $crate::foreign::Proxy>::Repr: $crate::grost::PartialDecode<'de, $f, M>,
    {
      fn partial_decode(
        r: &mut <$f as $crate::grost::Flavor>::Reader<'de>,
        sel: &<M as $crate::grost::Marker>::Selector,
        cx: &mut $crate::grost::DecodeCx<'_, $f>,
      ) -> Result<Self, $crate::grost::DecodeError> {
        let repr = <<$ty as $crate::foreign::Proxy>::Repr as $crate::grost::PartialDecode<'de, $f, M>>::partial_decode(r, sel, cx)?;
        <$ty as $crate::foreign::Proxy>::from_repr(repr)
      }
    }
    $crate::number_shape!(
      $f,
      $ty,
      <<$ty as $crate::foreign::Proxy>::Repr as $crate::grost::Encodable<$f>>::Value,
      <<$ty as $crate::foreign::Proxy>::Repr as $crate::grost::Encodable<$f>>::Single,
      <<$ty as $crate::foreign::Proxy>::Repr as $crate::grost::Encodable<$f>>::Element
    );
  };
  ($ty:ty: $($f:ty),+ $(,)?) => {
    $crate::whole_leaf!($ty);
    $crate::copied_leaf!($ty);
    impl $crate::numbers::Number for $ty {
      type Raw = <<$ty as $crate::foreign::Proxy>::Repr as $crate::numbers::Number>::Raw;
      fn from_raw(raw: Self::Raw) -> Option<Self> {
        let repr = <<$ty as $crate::foreign::Proxy>::Repr as $crate::numbers::Number>::from_raw(raw)?;
        <$ty as $crate::foreign::Proxy>::from_repr(repr).ok()
      }
    }
    $($crate::leaf!(@flavor $ty, $f);)+
  };
}
