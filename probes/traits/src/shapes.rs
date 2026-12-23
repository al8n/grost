//! `Selectable` and `Shape<F>` for the compositions. Again generic over the flavor.
use crate::grost::*;
use core::marker::PhantomData;
use std::{
  collections::{BTreeMap, BTreeSet},
  rc::Rc,
  sync::Arc,
};

/// The four list shapes of every type that is not a number.
#[macro_export]
macro_rules! vec_lists {
  () => {
    type ListRef<'a>
      = Vec<Self::Ref<'a>>
    where
      Self: 'a;
    type NullListRef<'a>
      = Vec<Option<Self::Ref<'a>>>
    where
      Self: 'a;
    type PartialListRef<'a>
      = Vec<Self::PartialRef<'a>>
    where
      Self: 'a;
    type NullPartialListRef<'a>
      = Vec<Option<Self::PartialRef<'a>>>
    where
      Self: 'a;
  };
}
/// The two lazy shapes of a type that has no level of its own to walk.
#[macro_export]
macro_rules! lazy_values {
  ($f:ty) => {
    type Lazy<RB: $crate::grost::Chunk> = $crate::shapes::LazyValue<RB, $f, Self>;
    type LazyPartial<RB: $crate::grost::Chunk> = $crate::shapes::LazyPartialValue<RB, $f, Self>;
    fn lazy<RB: $crate::grost::Chunk>(
      bytes: RB,
      place: $crate::grost::Place,
      _: &$crate::grost::DecodeCx<'_, $f>,
    ) -> Result<Self::Lazy<RB>, $crate::grost::DecodeError> {
      Ok($crate::shapes::LazyValue::new(bytes, place))
    }
    fn lazy_partial<RB: $crate::grost::Chunk>(
      bytes: RB,
      place: $crate::grost::Place,
      sel: <Self as $crate::grost::Selectable>::Selector,
      _: &$crate::grost::DecodeCx<'_, $f>,
    ) -> Result<Self::LazyPartial<RB>, $crate::grost::DecodeError> {
      Ok($crate::shapes::LazyPartialValue::new(bytes, place, sel))
    }
  };
}
/// What a number is under `$f`: it is itself wherever it stands, and its lists are the flavor's
/// own. The three markers are those of a value, of one behind an identifier, and of one in a packed
/// list.
#[macro_export]
macro_rules! number_shape {
  ($f:ty, $ty:ty, $value:ty, $single:ty, $element:ty) => {
    impl $crate::grost::Encodable<$f> for $ty {
      type Value = $value;
      type Single = $single;
      type Element = $element;
      const STREAM_ELEMENT: Option<<$f as $crate::grost::Flavor>::WireType> = None;
    }
    impl $crate::grost::Shape<$f> for $ty {
      type Ref<'a> = $ty;
      type PartialRef<'a> = $ty;
      type PartialRefValue<'a> = $ty;
      type ListRef<'a> = <$f as $crate::grost::Flavor>::NumberList<'a, $ty>;
      type NullListRef<'a> = <$f as $crate::grost::Flavor>::NumberList<'a, Option<$ty>>;
      type PartialListRef<'a> = <$f as $crate::grost::Flavor>::NumberList<'a, $ty>;
      type NullPartialListRef<'a> = <$f as $crate::grost::Flavor>::NumberList<'a, Option<$ty>>;
      $crate::lazy_values!($f);
      fn absent_ref<'a>() -> Option<$ty>
      where
        Self: 'a,
      {
        None
      }
      fn absent_partial_ref<'a>() -> Option<$ty>
      where
        Self: 'a,
      {
        None
      }
      fn decode_ref<'a>(
        r: &mut <$f as $crate::grost::Flavor>::Reader<'a>,
        cx: &mut $crate::grost::DecodeCx<'_, $f>,
      ) -> Result<$ty, $crate::grost::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::grost::Decode<'a, $f, $single>>::decode(r, cx)
      }
      fn decode_ref_element<'a>(
        r: &mut <$f as $crate::grost::Flavor>::Reader<'a>,
        cx: &mut $crate::grost::DecodeCx<'_, $f>,
      ) -> Result<$ty, $crate::grost::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::grost::Decode<'a, $f, $element>>::decode(r, cx)
      }
      fn decode_partial_ref<'a>(
        r: &mut <$f as $crate::grost::Flavor>::Reader<'a>,
        _: &(),
        cx: &mut $crate::grost::DecodeCx<'_, $f>,
      ) -> Result<$ty, $crate::grost::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::grost::Decode<'a, $f, $value>>::decode(r, cx)
      }
      fn decode_partial_ref_single<'a>(
        r: &mut <$f as $crate::grost::Flavor>::Reader<'a>,
        _: &(),
        cx: &mut $crate::grost::DecodeCx<'_, $f>,
      ) -> Result<$ty, $crate::grost::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::grost::Decode<'a, $f, $single>>::decode(r, cx)
      }
      fn decode_partial_ref_element<'a>(
        r: &mut <$f as $crate::grost::Flavor>::Reader<'a>,
        _: &(),
        cx: &mut $crate::grost::DecodeCx<'_, $f>,
      ) -> Result<$ty, $crate::grost::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::grost::Decode<'a, $f, $element>>::decode(r, cx)
      }
      fn check_form(
        r: &mut <$f as $crate::grost::Flavor>::Reader<'_>,
        place: $crate::grost::Place,
        cx: &mut $crate::grost::DecodeCx<'_, $f>,
      ) -> Result<(), $crate::grost::DecodeError> {
        match place {
          $crate::grost::Place::Single => {
            <$ty as $crate::grost::Decode<'_, $f, $single>>::decode(r, cx).map(|_| ())
          }
          $crate::grost::Place::Element => {
            <$ty as $crate::grost::Decode<'_, $f, $element>>::decode(r, cx).map(|_| ())
          }
        }
      }
    }
  };
}

/// A deferred value, read through `T`'s own functions on access.
pub struct LazyValue<RB, F, T> {
  bytes: RB,
  place: Place,
  _t: PhantomData<fn() -> (F, T)>,
}
impl<RB: Chunk, F: Flavor, T: Shape<F>> LazyValue<RB, F, T> {
  pub fn new(bytes: RB, place: Place) -> Self {
    Self {
      bytes,
      place,
      _t: PhantomData,
    }
  }
}
impl<RB: Chunk, F: Flavor, T: Shape<F>> LazyShape<F, T> for LazyValue<RB, F, T> {
  fn validate(&mut self, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    T::check_form(&mut F::reader(self.bytes.buffer()), self.place, cx)
  }
  fn to_eager<'a>(&'a self, cx: &mut DecodeCx<'_, F>) -> Result<T::Ref<'a>, DecodeError>
  where
    T: 'a,
  {
    let mut r = F::reader(self.bytes.buffer());
    match self.place {
      Place::Single => T::decode_ref(&mut r, cx),
      Place::Element => T::decode_ref_element(&mut r, cx),
    }
  }
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<T, DecodeError> {
    let r = self.to_eager(cx)?;
    <T::Ref<'_> as IntoOwnedShape<F, T>>::to_owned_shape(&r, cx)
  }
}
pub struct LazyPartialValue<RB, F, T: Selectable> {
  bytes: RB,
  place: Place,
  sel: T::Selector,
  _t: PhantomData<fn() -> (F, T)>,
}
impl<RB: Chunk, F: Flavor, T: Shape<F>> LazyPartialValue<RB, F, T> {
  pub fn new(bytes: RB, place: Place, sel: <T as Selectable>::Selector) -> Self {
    Self {
      bytes,
      place,
      sel,
      _t: PhantomData,
    }
  }
}
impl<RB: Chunk, F: Flavor, T: Shape<F>> LazyPartialShape<F, T> for LazyPartialValue<RB, F, T> {
  fn validate(&mut self, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    T::check_form(&mut F::reader(self.bytes.buffer()), self.place, cx)
  }
  fn to_eager<'a>(&'a self, cx: &mut DecodeCx<'_, F>) -> Result<T::PartialRef<'a>, DecodeError>
  where
    T: 'a,
  {
    let mut r = F::reader(self.bytes.buffer());
    match self.place {
      Place::Single => T::decode_partial_ref_single(&mut r, &self.sel, cx),
      Place::Element => T::decode_partial_ref_element(&mut r, &self.sel, cx),
    }
  }
  fn to_owned_shape(
    &self,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<<T as OwnedShape>::Partial, DecodeError> {
    let r = self.to_eager(cx)?;
    <T::PartialRef<'_> as IntoOwnedShape<F, <T as OwnedShape>::Partial>>::to_owned_shape(&r, cx)
  }
}

// --- Option<T>: refuses an Option inside it
impl<T: Selectable<Null = Never>> Selectable for Option<T> {
  type Selector = T::Selector;
  type Null = Maybe;
}
impl<T: OwnedShape + Selectable<Null = Never>> OwnedShape for Option<T> {
  type Partial = Option<T::Partial>;
  type PartialValue = T::PartialValue;
  fn absent() -> Option<Self> {
    Some(None)
  }
  fn into_partial(self) -> Self::Partial {
    self.map(T::into_partial)
  }
  fn into_partial_value(self) -> Option<T::PartialValue> {
    self.and_then(T::into_partial_value)
  }
  fn complete(partial: Self::Partial) -> Result<Self, Incomplete> {
    partial.map(T::complete).transpose()
  }
  fn complete_value(partial: T::PartialValue) -> Result<Self, Incomplete> {
    T::complete_value(partial).map(Some)
  }
}
impl<F: Flavor, T: Encodable<F> + Selectable<Null = Never>> Encodable<F> for Option<T> {
  type Value = <T as Encodable<F>>::Value;
  type Single = NullMarker<<T as Encodable<F>>::Single>;
  type Element = NullMarker<<T as Encodable<F>>::Element>;
  const STREAM_ELEMENT: Option<F::WireType> = T::STREAM_ELEMENT;
}
impl<F: Flavor, T: Shape<F> + Selectable<Null = Never>> Shape<F> for Option<T> {
  type Ref<'a>
    = Option<T::Ref<'a>>
  where
    Self: 'a;
  type PartialRef<'a>
    = Option<T::PartialRef<'a>>
  where
    Self: 'a;
  type PartialRefValue<'a>
    = T::PartialRefValue<'a>
  where
    Self: 'a;
  type ListRef<'a>
    = T::NullListRef<'a>
  where
    Self: 'a;
  type NullListRef<'a>
    = Vec<Option<Option<T::Ref<'a>>>>
  where
    Self: 'a; // no field reaches it: Option<Option<T>> is not `Selectable`
  type PartialListRef<'a>
    = T::NullPartialListRef<'a>
  where
    Self: 'a;
  type NullPartialListRef<'a>
    = Vec<Option<Option<T::PartialRef<'a>>>>
  where
    Self: 'a;
  lazy_values!(F);
  #[cfg(feature = "later")]
  fn decode_stream<'de>(
    records: F::Record<'de>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    T::decode_stream(records, cx).map(Some)
  }
  fn absent_ref<'a>() -> Option<Self::Ref<'a>>
  where
    Self: 'a,
  {
    Some(None)
  }
  fn absent_partial_ref<'a>() -> Option<Self::PartialRef<'a>>
  where
    Self: 'a,
  {
    Some(None)
  }
  fn decode_ref<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a,
  {
    T::decode_ref(r, cx).map(Some)
  }
  fn decode_ref_element<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a,
  {
    T::decode_ref_element(r, cx).map(Some)
  }
  fn decode_partial_ref<'a>(
    r: &mut F::Reader<'a>,
    sel: &T::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRefValue<'a>, DecodeError>
  where
    Self: 'a,
  {
    T::decode_partial_ref(r, sel, cx)
  }
  fn decode_partial_ref_single<'a>(
    r: &mut F::Reader<'a>,
    sel: &T::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRef<'a>, DecodeError>
  where
    Self: 'a,
  {
    T::decode_partial_ref_single(r, sel, cx).map(Some)
  }
  fn decode_partial_ref_element<'a>(
    r: &mut F::Reader<'a>,
    sel: &T::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRef<'a>, DecodeError>
  where
    Self: 'a,
  {
    T::decode_partial_ref_element(r, sel, cx).map(Some)
  }
  fn check_form(
    r: &mut F::Reader<'_>,
    place: Place,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError> {
    T::check_form(r, place, cx)
  }
}

// --- pointers and references
/// What points to a `T` says what `T` says, and is written as `T` is. A reference stops here.
macro_rules! points_to { ($($ty:ty),*) => {$(
  impl<T: Selectable + ?Sized> Selectable for $ty {
    type Selector = T::Selector;
    type Null = T::Null;
  }
  impl<F: Flavor, T: Encodable<F> + ?Sized> Encodable<F> for $ty {
    type Value = <T as Encodable<F>>::Value;
    type Single = <T as Encodable<F>>::Single;
    type Element = <T as Encodable<F>>::Element;
    const STREAM_ELEMENT: Option<F::WireType> = <T as Encodable<F>>::STREAM_ELEMENT;
  }
)*} }
points_to!(&T, Box<T>, Rc<T>, Arc<T>);

impl<T: OwnedShape> OwnedShape for Box<T> {
  type Partial = Box<T::Partial>;
  type PartialValue = Box<T::PartialValue>;
  fn absent() -> Option<Self> {
    T::absent().map(Box::new)
  }
  fn into_partial(self) -> Self::Partial {
    Box::new(T::into_partial(*self))
  }
  fn into_partial_value(self) -> Option<Self::PartialValue> {
    T::into_partial_value(*self).map(Box::new)
  }
  fn complete(partial: Self::Partial) -> Result<Self, Incomplete> {
    T::complete(*partial).map(Box::new)
  }
  fn complete_value(partial: Self::PartialValue) -> Result<Self, Incomplete> {
    T::complete_value(*partial).map(Box::new)
  }
}
/// `Rc` and `Arc` cannot give away what they point to, so `T` and its partial shapes have to be
/// `Clone`. They keep their pointer in the owned partial shape.
macro_rules! shared_pointer { ($($ptr:ident),*) => {$(
  impl<T> OwnedShape for $ptr<T>
  where
    T: OwnedShape + Clone,
    T::Partial: Clone,
    T::PartialValue: Clone,
  {
    type Partial = $ptr<T::Partial>;
    type PartialValue = $ptr<T::PartialValue>;
    fn absent() -> Option<Self> { T::absent().map($ptr::new) }
    fn into_partial(self) -> Self::Partial { $ptr::new(T::into_partial($ptr::unwrap_or_clone(self))) }
    fn into_partial_value(self) -> Option<Self::PartialValue> { T::into_partial_value($ptr::unwrap_or_clone(self)).map($ptr::new) }
    fn complete(partial: Self::Partial) -> Result<Self, Incomplete> { T::complete($ptr::unwrap_or_clone(partial)).map($ptr::new) }
    fn complete_value(partial: Self::PartialValue) -> Result<Self, Incomplete> { T::complete_value($ptr::unwrap_or_clone(partial)).map($ptr::new) }
  }
)*} }
shared_pointer!(Rc, Arc);

/// Every pointer borrows as a `Box`.
macro_rules! pointer_shape { ($ptr:ident [$($bound:tt)*]) => {
impl<F: Flavor, T: Shape<F>> Shape<F> for $ptr<T>
where
  $($bound)*
{
  type Ref<'a>
    = Box<T::Ref<'a>>
  where
    Self: 'a;
  type PartialRef<'a>
    = Box<T::PartialRef<'a>>
  where
    Self: 'a;
  type PartialRefValue<'a>
    = Box<T::PartialRefValue<'a>>
  where
    Self: 'a;
  vec_lists!();
  lazy_values!(F);
  fn absent_ref<'a>() -> Option<Self::Ref<'a>>
  where
    Self: 'a,
  {
    T::absent_ref().map(Box::new)
  }
  fn absent_partial_ref<'a>() -> Option<Self::PartialRef<'a>>
  where
    Self: 'a,
  {
    T::absent_partial_ref().map(Box::new)
  }
  fn decode_ref<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a,
  {
    T::decode_ref(r, cx).map(Box::new)
  }
  fn decode_ref_element<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a,
  {
    T::decode_ref_element(r, cx).map(Box::new)
  }
  fn decode_partial_ref<'a>(
    r: &mut F::Reader<'a>,
    sel: &T::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRefValue<'a>, DecodeError>
  where
    Self: 'a,
  {
    T::decode_partial_ref(r, sel, cx).map(Box::new)
  }
  fn decode_partial_ref_single<'a>(
    r: &mut F::Reader<'a>,
    sel: &T::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRef<'a>, DecodeError>
  where
    Self: 'a,
  {
    T::decode_partial_ref_single(r, sel, cx).map(Box::new)
  }
  fn decode_partial_ref_element<'a>(
    r: &mut F::Reader<'a>,
    sel: &T::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRef<'a>, DecodeError>
  where
    Self: 'a,
  {
    T::decode_partial_ref_element(r, sel, cx).map(Box::new)
  }
  fn check_form(
    r: &mut F::Reader<'_>,
    place: Place,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError> {
    T::check_form(r, place, cx)
  }
}
} }
pointer_shape!(Box []);
pointer_shape!(Rc [T: Clone, <T as OwnedShape>::Partial: Clone, <T as OwnedShape>::PartialValue: Clone]);
pointer_shape!(Arc [T: Clone, <T as OwnedShape>::Partial: Clone, <T as OwnedShape>::PartialValue: Clone]);

/// A container's value has one form, wherever it stands: the four other decoders are the first two.
macro_rules! one_form {
  () => {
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
    fn decode_ref_element<'a>(
      r: &mut F::Reader<'a>,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self::Ref<'a>, DecodeError>
    where
      Self: 'a,
    {
      <Self as Shape<F>>::decode_ref(r, cx)
    }
    fn decode_partial_ref_single<'a>(
      r: &mut F::Reader<'a>,
      sel: &Self::Selector,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self::PartialRef<'a>, DecodeError>
    where
      Self: 'a,
    {
      <Self as Shape<F>>::decode_partial_ref(r, sel, cx)
    }
    fn decode_partial_ref_element<'a>(
      r: &mut F::Reader<'a>,
      sel: &Self::Selector,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self::PartialRef<'a>, DecodeError>
    where
      Self: 'a,
    {
      <Self as Shape<F>>::decode_partial_ref(r, sel, cx)
    }
  };
}

// --- Vec<T>, and [T], which is written and never read
macro_rules! list { ($($ty:ty),*) => {$(
  impl<T: Selectable> Selectable for $ty {
    type Selector = T::Selector;
    type Null = Never;
  }
  impl<F: Flavor, T: Encodable<F>> Encodable<F> for $ty {
    type Value = ListMarker<<T as Encodable<F>>::Element>;
    type Single = ListMarker<<T as Encodable<F>>::Element>;
    type Element = ListMarker<<T as Encodable<F>>::Element>;
    const STREAM_ELEMENT: Option<F::WireType> = <<T as Encodable<F>>::Single as Wire<F>>::WIRE_TYPE;
  }
)*} }
list!(Vec<T>, [T]);
impl<T: OwnedShape> OwnedShape for Vec<T> {
  type Partial = Vec<T::Partial>;
  type PartialValue = Vec<T::Partial>;
  fn absent() -> Option<Self> {
    None
  } // an empty list is written, so a missing one is an error
  fn into_partial(self) -> Self::Partial {
    self.into_iter().map(T::into_partial).collect()
  }
  fn into_partial_value(self) -> Option<Self::Partial> {
    Some(self.into_partial())
  }
  fn complete(partial: Self::Partial) -> Result<Self, Incomplete> {
    partial.into_iter().map(T::complete).collect()
  }
  fn complete_value(partial: Self::Partial) -> Result<Self, Incomplete> {
    Self::complete(partial)
  }
}
impl<F: Flavor, T: Shape<F>> Shape<F> for Vec<T> {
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
  vec_lists!();
  lazy_values!(F);
  one_form!();
  #[cfg(feature = "later")]
  fn decode_stream<'de>(
    records: F::Record<'de>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    let mut out = Vec::new();
    let mut sink = Each {
      size: size_of::<T>(),
      null: || T::absent(),
      one: |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>| {
        <T as Decode<'de, F, <T as Encodable<F>>::Single>>::decode(r, cx)
      },
      put: Push(&mut out),
    };
    F::read_stream::<<T as Encodable<F>>::Single, _>(records, &mut sink, cx)?;
    Ok(out)
  }
  fn check_form(
    r: &mut F::Reader<'_>,
    _: Place,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError> {
    F::read_list::<<T as Encodable<F>>::Element, _>(r, &mut Discard::<T>::new(), cx)
  }
  fn decode_ref<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a,
  {
    <T::ListRef<'a> as ReadList<'a, F, <T as Encodable<F>>::Element, T::Ref<'a>>>::read(
      r,
      || T::absent_ref(),
      |r, cx| T::decode_ref_element(r, cx),
      cx,
    )
  }
  fn decode_partial_ref<'a>(
    r: &mut F::Reader<'a>,
    sel: &T::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRefValue<'a>, DecodeError>
  where
    Self: 'a,
  {
    <T::PartialListRef<'a> as ReadList<'a, F, <T as Encodable<F>>::Element, T::PartialRef<'a>>>::read(
      r,
      || T::absent_partial_ref(),
      |r, cx| T::decode_partial_ref_element(r, sel, cx),
      cx,
    )
  }
}

// --- BTreeSet<T>: a member is a leaf, never null and never partial
impl<T: Selectable<Selector = (), Null = Never>> Selectable for BTreeSet<T> {
  type Selector = ();
  type Null = Never;
}
impl<T> OwnedShape for BTreeSet<T>
where
  T: OwnedShape<Partial = T> + Selectable<Selector = (), Null = Never> + Ord,
{
  type Partial = Self;
  type PartialValue = Self;
  fn absent() -> Option<Self> {
    None
  }
  fn into_partial(self) -> Self {
    self
  }
  fn into_partial_value(self) -> Option<Self> {
    Some(self)
  }
  fn complete(partial: Self) -> Result<Self, Incomplete> {
    Ok(partial)
  }
  fn complete_value(partial: Self) -> Result<Self, Incomplete> {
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
  vec_lists!();
  lazy_values!(F);
  one_form!();
  fn check_form(
    r: &mut F::Reader<'_>,
    _: Place,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError> {
    F::read_list::<<T as Encodable<F>>::Element, _>(r, &mut Discard::<T>::new(), cx)
  }
  fn decode_ref<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a,
  {
    <T::ListRef<'a> as ReadList<'a, F, <T as Encodable<F>>::Element, T::Ref<'a>>>::read(
      r,
      || T::absent_ref(),
      |r, cx| T::decode_ref_element(r, cx),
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
      || T::absent_partial_ref(),
      |r, cx| T::decode_partial_ref_element(r, &(), cx),
      cx,
    )
  }
}

// --- BTreeMap<K, V>: a key is never null and never partial
impl<K: Selectable<Null = Never>, V: Selectable> Selectable for BTreeMap<K, V> {
  type Selector = V::Selector;
  type Null = Never;
}
impl<K: OwnedShape + Selectable<Null = Never> + Ord, V: OwnedShape> OwnedShape for BTreeMap<K, V> {
  type Partial = BTreeMap<K, V::Partial>;
  type PartialValue = BTreeMap<K, V::Partial>;
  fn absent() -> Option<Self> {
    None
  }
  fn into_partial(self) -> Self::Partial {
    self
      .into_iter()
      .map(|(k, v)| (k, v.into_partial()))
      .collect()
  }
  fn into_partial_value(self) -> Option<Self::Partial> {
    Some(self.into_partial())
  }
  fn complete(partial: Self::Partial) -> Result<Self, Incomplete> {
    partial
      .into_iter()
      .map(|(k, v)| V::complete(v).map(|v| (k, v)))
      .collect()
  }
  fn complete_value(partial: Self::Partial) -> Result<Self, Incomplete> {
    Self::complete(partial)
  }
}
impl<F: Flavor, K: Encodable<F> + Selectable<Null = Never>, V: Encodable<F>> Encodable<F>
  for BTreeMap<K, V>
where
  <K as Encodable<F>>::Element: KeyMarker,
{
  type Value = MapMarker<<K as Encodable<F>>::Element, <V as Encodable<F>>::Element>;
  type Single = MapMarker<<K as Encodable<F>>::Element, <V as Encodable<F>>::Element>;
  type Element = MapMarker<<K as Encodable<F>>::Element, <V as Encodable<F>>::Element>;
  const STREAM_ELEMENT: Option<F::WireType> = Some(F::MAP);
}
impl<F: Flavor, K: Shape<F> + Selectable<Null = Never> + Ord, V: Shape<F>> Shape<F>
  for BTreeMap<K, V>
where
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
  vec_lists!();
  lazy_values!(F);
  one_form!();
  fn check_form(
    r: &mut F::Reader<'_>,
    _: Place,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError> {
    let mut sink = Discard::<(K, V)>::new();
    F::read_map::<<K as Encodable<F>>::Element, <V as Encodable<F>>::Element, _>(r, &mut sink, cx)
  }
  fn decode_ref<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a,
  {
    let mut out = Vec::new();
    let mut sink = Pairs {
      key: None,
      v: PhantomData,
      vn: || V::absent_ref(),
      kd: |r: &mut F::Reader<'a>, cx: &mut DecodeCx<'_, F>| K::decode_ref_element(r, cx),
      vd: |r: &mut F::Reader<'a>, cx: &mut DecodeCx<'_, F>| V::decode_ref_element(r, cx),
      put: |k, v| {
        out.push((k, v));
        Ok(())
      },
    };
    F::read_map::<<K as Encodable<F>>::Element, <V as Encodable<F>>::Element, _>(r, &mut sink, cx)?;
    Ok(out)
  }
  fn decode_partial_ref<'a>(
    r: &mut F::Reader<'a>,
    sel: &V::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRefValue<'a>, DecodeError>
  where
    Self: 'a,
  {
    let mut out = Vec::new();
    let mut sink = Pairs {
      key: None,
      v: PhantomData,
      vn: || V::absent_partial_ref(),
      kd: |r: &mut F::Reader<'a>, cx: &mut DecodeCx<'_, F>| K::decode_ref_element(r, cx),
      vd: |r: &mut F::Reader<'a>, cx: &mut DecodeCx<'_, F>| {
        V::decode_partial_ref_element(r, sel, cx)
      },
      put: |k, v| {
        out.push((k, v));
        Ok(())
      },
    };
    F::read_map::<<K as Encodable<F>>::Element, <V as Encodable<F>>::Element, _>(r, &mut sink, cx)?;
    Ok(out)
  }
}
