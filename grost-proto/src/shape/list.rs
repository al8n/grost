use crate::{
  codec::{EachRef, Encode, PartialEncode, Select, Whole},
  context::{SizeCx, WriteCx},
  error::EncodeError,
  flavor::Flavor,
  marker::{ListMarker, Wire},
  shape::{Encodable, Never, Selectable},
};

/// What is written as a list. The type needs `iter`.
macro_rules! list {
  ($($ty:ty),*) => {$(
    impl<T: Selectable> Selectable for $ty {
      type Selector = T::Selector;
      type Null = Never;
    }

    impl<F: Flavor, T: Encodable<F>> Encodable<F> for $ty {
      type Value = ListMarker<<T as Encodable<F>>::Element>;
      type Single = ListMarker<<T as Encodable<F>>::Element>;
      type Element = ListMarker<<T as Encodable<F>>::Element>;
      const STREAM_ELEMENT: Option<F::WireType> =
        <<T as Encodable<F>>::Single as Wire<F>>::WIRE_TYPE;
    }

    impl<F: Flavor, M: Wire<F>, T: Encode<F, M>> Encode<F, ListMarker<M>> for $ty {
      fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
        F::list_len::<M, T, _, _>(self.iter(), &Whole, cx)
      }

      fn encode(
        &self,
        out: &mut F::Writer<'_>,
        cx: &mut WriteCx<'_, F>,
      ) -> Result<(), EncodeError> {
        F::write_list::<M, T, _, _>(self.iter(), &Whole, out, cx)
      }
    }

    impl<F: Flavor, M: Wire<F>, T: PartialEncode<F, M>> PartialEncode<F, ListMarker<M>> for $ty {
      fn partial_encoded_len(&self, sel: &M::Selector, cx: &mut SizeCx<'_, F>) -> usize {
        F::list_len::<M, T, _, _>(self.iter(), &Select(sel), cx)
      }

      fn partial_encode(
        &self,
        sel: &M::Selector,
        out: &mut F::Writer<'_>,
        cx: &mut WriteCx<'_, F>,
      ) -> Result<(), EncodeError> {
        F::write_list::<M, T, _, _>(self.iter(), &Select(sel), out, cx)
      }
    }

    impl<T> EachRef<T> for $ty {
      #[inline]
      fn each<X>(&self, f: impl FnMut(&T) -> Result<(), X>) -> Result<(), X> {
        self.iter().try_for_each(f)
      }
    }
  )*};
}
list!([T]);

#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) use owned::{add, one_form, vec_lists};

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  use std::vec::Vec;

  use super::*;
  use crate::{
    codec::{Decode, Each, Grow, PartialDecode, Put, ReadList},
    context::DecodeCx,
    error::{CompleteError, DecodeError, Edited},
    limits::Budget,
    shape::{Complete, IntoOwnedList, IntoOwnedShape, Keep, OwnedShape, Shape},
  };

  /// The four lists of every type that is not a number: each is a `Vec` of borrows.
  macro_rules! vec_lists {
    () => {
      type ListRef<'a>
        = std::vec::Vec<Self::Ref<'a>>
      where
        Self: 'a;
      type NullListRef<'a>
        = std::vec::Vec<Option<Self::Ref<'a>>>
      where
        Self: 'a;
      type PartialListRef<'a>
        = std::vec::Vec<Self::PartialRef<'a>>
      where
        Self: 'a;
      type NullPartialListRef<'a>
        = std::vec::Vec<Option<Self::PartialRef<'a>>>
      where
        Self: 'a;
    };
  }
  pub(crate) use vec_lists;

  /// For a type whose value has one form under `$f`, wherever it stands: the other
  /// decoders are `decode_ref` and `decode_partial_ref`.
  macro_rules! one_form {
    ($f:ty) => {
      fn decode_ref_element<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        cx: &mut $crate::context::DecodeCx<'_, $f>,
      ) -> Result<Self::Ref<'a>, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <Self as $crate::shape::Shape<$f>>::decode_ref(r, cx)
      }

      fn decode_partial_ref_single<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        sel: &<Self as $crate::shape::Selectable>::Selector,
        cx: &mut $crate::context::DecodeCx<'_, $f>,
      ) -> Result<Self::PartialRef<'a>, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <Self as $crate::shape::Shape<$f>>::decode_partial_ref(r, sel, cx)
      }

      fn decode_partial_ref_element<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        sel: &<Self as $crate::shape::Selectable>::Selector,
        cx: &mut $crate::context::DecodeCx<'_, $f>,
      ) -> Result<Self::PartialRef<'a>, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <Self as $crate::shape::Shape<$f>>::decode_partial_ref(r, sel, cx)
      }
    };
  }
  pub(crate) use one_form;

  list!(Vec<T>);

  impl<T> Put<T> for &mut Vec<T> {
    #[inline]
    fn reserve(&mut self, n: usize, at: usize, budget: &mut Budget) -> Result<(), DecodeError> {
      budget.charge_elements(n, size_of::<T>(), at)?;
      self.reserve_exact(n);
      Ok(())
    }

    #[inline]
    fn room_for(&mut self, _: &T, at: usize, budget: &mut Budget) -> Result<(), DecodeError> {
      budget.make_room(self, 1, 0, at)
    }

    #[inline]
    fn put(&mut self, item: T, _: usize) -> Result<(), DecodeError> {
      self.push(item);
      Ok(())
    }
  }

  /// Adds what `more` holds, which is paid for. Room beside that is taken from the `budget` first.
  pub(crate) fn add<T>(
    mut list: Vec<T>,
    mut more: Vec<T>,
    at: usize,
    budget: &mut Budget,
  ) -> Result<Vec<T>, DecodeError> {
    budget.make_room(&mut list, more.len(), more.capacity(), at)?;
    list.append(&mut more);
    Ok(list)
  }

  /// A borrowed set and a borrowed map are lists too, and keep what comes twice.
  impl<'a, F: Flavor, R> Grow<'a, F, R> for Vec<R> {
    #[inline]
    fn grow(
      container: &mut Option<Self>,
      item: R,
      at: usize,
      _: F::Record<'a>,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<(), DecodeError> {
      let list = container.get_or_insert_default();
      cx.budget().make_room(list, 1, 0, at)?;
      list.push(item);
      Ok(())
    }

    fn join(
      self,
      more: Self,
      at: usize,
      _: F::Record<'a>,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self, DecodeError> {
      add(self, more, at, cx.budget())
    }
  }

  /// The elements of `list`, each made into another one by `f`. Somebody has paid for what they grow
  /// by.
  fn mapped<T, U>(
    list: Vec<T>,
    f: impl FnMut(T) -> Result<U, CompleteError>,
  ) -> Result<Vec<U>, CompleteError> {
    let count = list.len();
    let items = list.into_iter().map(f);
    if size_of::<U>() <= size_of::<T>() && align_of::<U>() == align_of::<T>() {
      // They stay in the memory of the list, which an allocator lets them do where the alignments are
      // equal.
      return items.collect();
    }
    // A `Vec` that grew by itself could take twice what was charged.
    let mut list = Vec::with_capacity(count);
    for item in items {
      list.push(item?);
    }
    Ok(list)
  }

  impl<T: OwnedShape> OwnedShape for Vec<T> {
    type Partial = Vec<T::Partial>;
    type PartialValue = Vec<T::Partial>;
  }

  /// An empty list is written, so a missing one is an error, and `absent` keeps its body.
  impl<T: Complete> Complete for Vec<T> {
    fn into_partial(self, budget: &mut Budget) -> Result<Self::Partial, CompleteError> {
      budget.charge_growth::<T, T::Partial>(self.len())?;
      mapped(self, |item| item.into_partial(budget))
    }

    fn into_partial_value(
      self,
      budget: &mut Budget,
    ) -> Result<Option<Self::PartialValue>, CompleteError> {
      Complete::into_partial(self, budget).map(Some)
    }

    fn complete(partial: Self::Partial, budget: &mut Budget) -> Result<Self, CompleteError> {
      budget.charge_growth::<T::Partial, T>(partial.len())?;
      mapped(partial, |item| T::complete(item, budget))
    }

    fn complete_value(
      partial: Self::PartialValue,
      budget: &mut Budget,
    ) -> Result<Self, CompleteError> {
      Self::complete(partial, budget)
    }
  }

  impl<S, R: Keep<S>> Keep<S> for Vec<R> {
    fn keep(&mut self, sel: &S) -> Result<(), Edited> {
      self.iter_mut().try_for_each(|r| Keep::keep(r, sel))
    }
  }

  impl<'de, F: Flavor, M: Wire<F>, T: Decode<'de, F, M>> Decode<'de, F, ListMarker<M>> for Vec<T> {
    fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
      <Self as ReadList<'de, F, M, T>>::read(r, T::null, T::decode, cx)
    }

    fn merge(self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let more = <Self as Decode<'de, F, ListMarker<M>>>::decode(r, cx)?;
      add(self, more, at, cx.budget())
    }
  }

  impl<'de, F: Flavor, M: Wire<F>, T: PartialDecode<'de, F, M>> PartialDecode<'de, F, ListMarker<M>>
    for Vec<T>
  {
    fn partial_decode(
      r: &mut F::Reader<'de>,
      sel: &M::Selector,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self, DecodeError> {
      <Self as ReadList<'de, F, M, T>>::read(r, T::null, |r, cx| T::partial_decode(r, sel, cx), cx)
    }

    fn partial_merge(
      self,
      r: &mut F::Reader<'de>,
      sel: &M::Selector,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let more = <Self as PartialDecode<'de, F, ListMarker<M>>>::partial_decode(r, sel, cx)?;
      add(self, more, at, cx.budget())
    }
  }

  impl<'a, F: Flavor, M: Wire<F>, R> ReadList<'a, F, M, R> for Vec<R> {
    fn read(
      r: &mut F::Reader<'a>,
      null: impl Fn(usize, &mut DecodeCx<'_, F>) -> Result<Option<R>, DecodeError>,
      one: impl FnMut(&mut F::Reader<'a>, &mut DecodeCx<'_, F>) -> Result<R, DecodeError>,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self, DecodeError> {
      let mut items = Vec::new();
      F::read_list::<M, _, _>(r, &mut Each::new(null, one, &mut items), cx)?;
      Ok(items)
    }
  }

  impl<F: Flavor, T, R: IntoOwnedShape<F, T>> IntoOwnedList<F, T> for Vec<R> {
    fn len(&self) -> usize {
      Vec::len(self)
    }

    fn each_owned(
      &self,
      cx: &mut DecodeCx<'_, F>,
      mut push: impl FnMut(T) -> Result<(), DecodeError>,
    ) -> Result<(), DecodeError> {
      self.iter().try_for_each(|r| push(r.to_owned_shape(cx)?))
    }
  }

  /// From any borrowed list of elements that become `T`: a `Vec` of them, or a view of numbers.
  impl<F: Flavor, T, L: IntoOwnedList<F, T>> IntoOwnedShape<F, Vec<T>> for L {
    fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<Vec<T>, DecodeError> {
      let count = <L as IntoOwnedList<F, T>>::len(self);
      cx.charge_copy(count, size_of::<T>())?;
      let mut items = Vec::with_capacity(count);
      <L as IntoOwnedList<F, T>>::each_owned(self, cx, |item| {
        items.push(item);
        Ok(())
      })?;
      Ok(items)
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
    one_form!(F);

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
      sel: &T::Selector,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self::PartialRefValue<'a>, DecodeError>
    where
      Self: 'a,
    {
      <T::PartialListRef<'a> as ReadList<'a, F, <T as Encodable<F>>::Element, T::PartialRef<'a>>>::read(
        r,
        T::null_partial_ref,
        |r, cx| T::decode_partial_ref_element(r, sel, cx),
        cx,
      )
    }
  }
}
