//! A list container of a user's own, in the user's crate: a newtype over `Vec` that implements
//! vitrina's `Sequence`.
use crate::Scope;
use traits::{grost::*, lazy_values, list_codec, vec_lists};
use vitrina::{Nullness, Sequence};

#[derive(Clone, Debug, PartialEq)]
pub struct Ring<T>(Vec<T>);
impl<T> Ring<T> {
  pub const fn new() -> Self {
    Self(Vec::new())
  }
  pub fn iter(&self) -> core::slice::Iter<'_, T> {
    self.0.iter()
  }
}
impl<T> From<Vec<T>> for Ring<T> {
  fn from(items: Vec<T>) -> Self {
    Self(items)
  }
}
impl<T> Sequence for Ring<T> {
  type Item = T;
  fn as_slice(&self) -> &[T] {
    &self.0
  }
  fn as_mut_slice(&mut self) -> &mut [T] {
    &mut self.0
  }
  fn push(&mut self, item: T) {
    self.0.push(item)
  }
  fn insert(&mut self, index: usize, item: T) {
    self.0.insert(index, item)
  }
  fn remove(&mut self, index: usize) -> T {
    self.0.remove(index)
  }
  fn pop(&mut self) -> Option<T> {
    self.0.pop()
  }
  fn retain<P: FnMut(&T) -> bool>(&mut self, pred: P) {
    self.0.retain(pred)
  }
  fn truncate(&mut self, len: usize) {
    self.0.truncate(len)
  }
  fn reserve_exact(&mut self, additional: usize) {
    self.0.reserve_exact(additional)
  }
}
impl<T> Nullness<Scope> for Ring<T> {
  type NonNull = Self;
}
list_codec!(Ring);

/// What a `Ring` borrows as. The conversion from a borrowed list to a `Vec` is written over every
/// list type, in the crate that owns the trait. A user's crate cannot write one that way, so its
/// borrowed list has a type of its own around the element's.
#[derive(Clone, Debug)]
pub struct RingRef<L>(pub L);
impl<F: Flavor, M: Wire<F>, L: Encode<F, M>> Encode<F, M> for RingRef<L> {
  fn present(&self) -> bool {
    self.0.present()
  }
  fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    self.0.encoded_len(cx)
  }
  fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    self.0.encode(out, cx)
  }
}
impl<F: Flavor, M: Wire<F>, L: PartialEncode<F, M>> PartialEncode<F, M> for RingRef<L> {
  fn partial_encoded_len(&self, sel: &M::Selector, cx: &mut SizeCx<'_, F>) -> usize {
    self.0.partial_encoded_len(sel, cx)
  }
  fn partial_encode(
    &self,
    sel: &M::Selector,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    self.0.partial_encode(sel, out, cx)
  }
}
impl<F: Flavor, M: Wire<F>, L: Forward<F, M>> Forward<F, M> for RingRef<L> {
  fn check(&self, ctx: &F::Context) -> Result<(), EncodeError> {
    self.0.check(ctx)
  }
  fn forward_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    self.0.forward_len(cx)
  }
  fn forward(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    self.0.forward(out, cx)
  }
}
impl<F: Flavor, T, L: IntoOwnedList<F, T>> IntoOwnedShape<F, Ring<T>> for RingRef<L> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<Ring<T>, DecodeError> {
    <L as IntoOwnedShape<F, Vec<T>>>::to_owned_shape(&self.0, cx).map(Ring)
  }
}
impl<S, L: Keep<S>> Keep<S> for RingRef<L> {
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    self.0.keep(sel)
  }
}
impl<S, R: Keep<S>> Keep<S> for Ring<R> {
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    self.0.keep(sel)
  }
}

impl<T: Selectable> Selectable for Ring<T> {
  type Selector = T::Selector;
  type Null = Never;
}
impl<T: OwnedShape> OwnedShape for Ring<T> {
  type Partial = Ring<T::Partial>;
  type PartialValue = Ring<T::Partial>;
  fn absent() -> Option<Self> {
    None
  }
  fn into_partial(self) -> Self::Partial {
    Ring(<Vec<T> as OwnedShape>::into_partial(self.0))
  }
  fn into_partial_value(self) -> Option<Self::PartialValue> {
    Some(self.into_partial())
  }
  fn complete(partial: Self::Partial) -> Result<Self, Incomplete> {
    <Vec<T> as OwnedShape>::complete(partial.0).map(Ring)
  }
  fn complete_value(partial: Self::PartialValue) -> Result<Self, Incomplete> {
    Self::complete(partial)
  }
}
/// Under every flavor, from here: the flavor lays the list out, and the element names the borrowed
/// list.
impl<F: Flavor, T: Encodable<F>> Encodable<F> for Ring<T> {
  type Value = ListMarker<<T as Encodable<F>>::Element>;
  type Single = ListMarker<<T as Encodable<F>>::Element>;
  type Element = ListMarker<<T as Encodable<F>>::Element>;
  const STREAM_ELEMENT: Option<F::WireType> = <<T as Encodable<F>>::Single as Wire<F>>::WIRE_TYPE;
}
impl<F: Flavor, T: Shape<F>> Shape<F> for Ring<T> {
  type Ref<'a>
    = RingRef<<T as Shape<F>>::ListRef<'a>>
  where
    Self: 'a;
  type PartialRef<'a>
    = RingRef<<T as Shape<F>>::PartialListRef<'a>>
  where
    Self: 'a;
  type PartialRefValue<'a>
    = RingRef<<T as Shape<F>>::PartialListRef<'a>>
  where
    Self: 'a;
  vec_lists!();
  lazy_values!(F);
  fn check_form(
    r: &mut F::Reader<'_>,
    place: Place,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError> {
    <Vec<T> as Shape<F>>::check_form(r, place, cx)
  }
  fn absent_ref<'a>() -> Option<Self::Ref<'a>>
  where
    Self: 'a,
  {
    None
  }
  fn absent_partial_ref<'a>() -> Option<Self::PartialRef<'a>>
  where
    Self: 'a,
  {
    None
  }
  fn decode_ref<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a,
  {
    <Vec<T> as Shape<F>>::decode_ref(r, cx).map(RingRef)
  }
  fn decode_ref_element<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a,
  {
    <Vec<T> as Shape<F>>::decode_ref(r, cx).map(RingRef)
  }
  fn decode_partial_ref<'a>(
    r: &mut F::Reader<'a>,
    sel: &T::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRefValue<'a>, DecodeError>
  where
    Self: 'a,
  {
    <Vec<T> as Shape<F>>::decode_partial_ref(r, sel, cx).map(RingRef)
  }
  fn decode_partial_ref_single<'a>(
    r: &mut F::Reader<'a>,
    sel: &T::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRef<'a>, DecodeError>
  where
    Self: 'a,
  {
    <Vec<T> as Shape<F>>::decode_partial_ref(r, sel, cx).map(RingRef)
  }
  fn decode_partial_ref_element<'a>(
    r: &mut F::Reader<'a>,
    sel: &T::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRef<'a>, DecodeError>
  where
    Self: 'a,
  {
    <Vec<T> as Shape<F>>::decode_partial_ref(r, sel, cx).map(RingRef)
  }
}
