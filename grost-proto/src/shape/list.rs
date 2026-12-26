/// What is written as a list. The type needs `iter`. `$alloc` is the parameter for its allocator,
/// with a comma in front, where it has one.
macro_rules! list {
  ([$($alloc:tt)*] $ty:ty) => {
    impl<T: $crate::shape::Selectable $($alloc)*> $crate::shape::Selectable for $ty {
      type Selector = T::Selector;
      type Null = $crate::shape::Never;
    }

    impl<F: $crate::flavor::Flavor, T: $crate::shape::Encodable<F> $($alloc)*>
      $crate::shape::Encodable<F> for $ty
    {
      type Value = $crate::marker::ListMarker<<T as $crate::shape::Encodable<F>>::Element>;
      type Single = $crate::marker::ListMarker<<T as $crate::shape::Encodable<F>>::Element>;
      type Element = $crate::marker::ListMarker<<T as $crate::shape::Encodable<F>>::Element>;
      const STREAM_ELEMENT: ::core::option::Option<F::WireType> =
        <<T as $crate::shape::Encodable<F>>::Single as $crate::marker::Wire<F>>::WIRE_TYPE;
    }

    impl<
      F: $crate::flavor::Flavor,
      M: $crate::marker::Wire<F>,
      T: $crate::codec::Encode<F, M> $($alloc)*
    > $crate::codec::Encode<F, $crate::marker::ListMarker<M>> for $ty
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
      T: $crate::codec::PartialEncode<F, M> $($alloc)*
    > $crate::codec::PartialEncode<F, $crate::marker::ListMarker<M>> for $ty
    {
      fn partial_encoded_len(
        &self,
        sel: &M::Selector,
        cx: &mut $crate::context::SizeCx<'_, F>,
      ) -> usize {
        F::list_len::<M, T, _, _>(self.iter(), &$crate::codec::Select(sel), cx)
      }

      fn partial_encode(
        &self,
        sel: &M::Selector,
        out: &mut F::Writer<'_>,
        cx: &mut $crate::context::WriteCx<'_, F>,
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        F::write_list::<M, T, _, _>(self.iter(), &$crate::codec::Select(sel), out, cx)
      }
    }

    impl<T $($alloc)*> $crate::codec::EachRef<T> for $ty {
      #[inline]
      fn each<X>(&self, f: impl FnMut(&T) -> ::core::result::Result<(), X>) -> ::core::result::Result<(), X> {
        self.iter().try_for_each(f)
      }
    }
  };
}
pub(crate) use list;
list!([][T]);

#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) use owned::{add, list_shape, mapped, one_form, push, vec_lists};

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  use std::{collections::VecDeque, vec::Vec};

  use crate::{
    alloc::Allocator,
    codec::{Decode, Each, Grow, PartialDecode, Put, ReadList},
    context::DecodeCx,
    error::{CompleteError, DecodeError, DecodeErrorKind, Edited},
    flavor::Flavor,
    limits::Budget,
    marker::{ListMarker, Wire},
    shape::{Complete, IntoOwnedList, IntoOwnedShape, Keep, OwnedShape},
  };

  /// The four lists of every type that is not a number: each is a `Vec` of borrows, over `$alloc`.
  macro_rules! vec_lists {
    ($alloc:ty) => {
      type ListRef<'a>
        = std::vec::Vec<Self::Ref<'a>, $alloc>
      where
        Self: 'a;
      type NullListRef<'a>
        = std::vec::Vec<Option<Self::Ref<'a>>, $alloc>
      where
        Self: 'a;
      type PartialListRef<'a>
        = std::vec::Vec<Self::PartialRef<'a>, $alloc>
      where
        Self: 'a;
      type NullPartialListRef<'a>
        = std::vec::Vec<Option<Self::PartialRef<'a>>, $alloc>
      where
        Self: 'a;
    };
  }
  pub(crate) use vec_lists;

  /// For a type whose value has one form under `$f`, wherever it stands: the other decoders are
  /// `decode_ref` and `decode_partial_ref`. `$alloc` is the allocator that it is read under.
  macro_rules! one_form {
    ($f:ty, $alloc:ty) => {
      fn decode_ref_element<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        cx: &mut $crate::context::DecodeCx<'_, $f, $alloc>,
      ) -> Result<Self::Ref<'a>, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <Self as $crate::shape::Shape<$f, $alloc>>::decode_ref(r, cx)
      }

      fn decode_partial_ref_single<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        sel: &<Self as $crate::shape::Selectable>::Selector,
        cx: &mut $crate::context::DecodeCx<'_, $f, $alloc>,
      ) -> Result<Self::PartialRef<'a>, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <Self as $crate::shape::Shape<$f, $alloc>>::decode_partial_ref(r, sel, cx)
      }

      fn decode_partial_ref_element<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        sel: &<Self as $crate::shape::Selectable>::Selector,
        cx: &mut $crate::context::DecodeCx<'_, $f, $alloc>,
      ) -> Result<Self::PartialRef<'a>, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <Self as $crate::shape::Shape<$f, $alloc>>::decode_partial_ref(r, sel, cx)
      }
    };
  }
  pub(crate) use one_form;

  list!([, A: Allocator] Vec<T, A>);
  // `VecDeque` is written as a list and not read.
  list!([] VecDeque<T>);

  /// Adds an element for which there is room. A `Vec` that is full would make room by itself, and
  /// end the process where there is none. No flavor of this crate brings it there, and one of
  /// another crate that gives more elements than it said is refused.
  #[inline]
  pub(crate) fn push<T, A: Allocator>(
    list: &mut Vec<T, A>,
    item: T,
    at: usize,
  ) -> Result<(), DecodeError> {
    if list.len() == list.capacity() {
      return Err(DecodeError::new(DecodeErrorKind::LengthMismatch, at));
    }
    list.push(item);
    Ok(())
  }

  impl<T, A: Allocator> Put<T> for &mut Vec<T, A> {
    #[inline]
    fn reserve<B>(
      &mut self,
      n: usize,
      at: usize,
      budget: &mut Budget<B>,
    ) -> Result<(), DecodeError> {
      budget.make_exact_room(self, n, at)
    }

    #[inline]
    fn room_for<B>(&mut self, _: &T, at: usize, budget: &mut Budget<B>) -> Result<(), DecodeError> {
      budget.make_room(self, 1, at)
    }

    #[inline]
    fn put(&mut self, item: T, at: usize) -> Result<(), DecodeError> {
      push(self, item, at)
    }
  }

  /// Adds what `more` holds, which is paid for. Room beside that is taken from the `budget` first.
  pub(crate) fn add<T, A: Allocator, B>(
    mut list: Vec<T, A>,
    mut more: Vec<T, A>,
    at: usize,
    budget: &mut Budget<B>,
  ) -> Result<Vec<T, A>, DecodeError> {
    budget.make_room_beside(&mut list, more.len(), more.capacity(), at)?;
    list.append(&mut more);
    Ok(list)
  }

  /// A borrowed set and a borrowed map are lists too, and keep what comes twice.
  impl<'a, F: Flavor, R, A: Allocator + Clone> Grow<'a, F, R, A> for Vec<R, A> {
    #[inline]
    fn grow(
      container: &mut Option<Self>,
      item: R,
      at: usize,
      _: F::Record<'a>,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<(), DecodeError> {
      let list = container.get_or_insert_with(|| cx.budget().list());
      cx.budget().make_room(list, 1, at)?;
      push(list, item, at)
    }

    fn join(
      self,
      more: Self,
      at: usize,
      _: F::Record<'a>,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<Self, DecodeError> {
      add(self, more, at, cx.budget())
    }
  }

  /// The elements of `list`, each made into another one by `f`, in a list from the same allocator
  /// with room for exactly as many. Somebody has paid for what they grow by.
  ///
  /// std's `collect` can leave them where they are. But where the new ones are smaller it gives a
  /// part of the memory back, and ends the process if the allocator refuses that.
  pub(crate) fn mapped<T, U, A: Allocator + Clone>(
    list: Vec<T, A>,
    mut f: impl FnMut(T) -> Result<U, CompleteError>,
  ) -> Result<Vec<U, A>, CompleteError> {
    let mut mapped = Vec::new_in(list.allocator().clone());
    mapped
      .try_reserve_exact(list.len())
      .map_err(|_| CompleteError::OutOfMemory)?;
    for item in list {
      // There is room for each, so this never makes any.
      mapped.push(f(item)?);
    }
    Ok(mapped)
  }

  impl<T: OwnedShape, A: Allocator> OwnedShape for Vec<T, A> {
    type Partial = Vec<T::Partial, A>;
    type PartialValue = Vec<T::Partial, A>;
  }

  /// An empty list is written, so a missing one is an error, and `absent` keeps its body.
  impl<T: Complete<A>, A: Allocator + Clone> Complete<A> for Vec<T, A> {
    fn into_partial(self, budget: &mut Budget<A>) -> Result<Self::Partial, CompleteError> {
      T::list_into_partial(self, budget)
    }

    fn into_partial_value(
      self,
      budget: &mut Budget<A>,
    ) -> Result<Option<Self::PartialValue>, CompleteError> {
      T::list_into_partial(self, budget).map(Some)
    }

    fn complete(partial: Self::Partial, budget: &mut Budget<A>) -> Result<Self, CompleteError> {
      T::complete_list(partial, budget)
    }

    fn complete_value(
      partial: Self::PartialValue,
      budget: &mut Budget<A>,
    ) -> Result<Self, CompleteError> {
      T::complete_list(partial, budget)
    }
  }

  impl<S, R: Keep<S>, A: Allocator> Keep<S> for Vec<R, A> {
    fn keep(&mut self, sel: &S) -> Result<(), Edited> {
      self.iter_mut().try_for_each(|r| Keep::keep(r, sel))
    }
  }

  impl<'de, F, M, T, A> Decode<'de, F, ListMarker<M>, A> for Vec<T, A>
  where
    F: Flavor,
    M: Wire<F>,
    T: Decode<'de, F, M, A>,
    A: Allocator + Clone,
  {
    fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError> {
      <Self as ReadList<'de, F, M, T, A>>::read(r, T::null, T::decode, cx)
    }

    fn merge(
      self,
      r: &mut F::Reader<'de>,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let more = <Self as Decode<'de, F, ListMarker<M>, A>>::decode(r, cx)?;
      add(self, more, at, cx.budget())
    }
  }

  impl<'de, F, M, T, A> PartialDecode<'de, F, ListMarker<M>, A> for Vec<T, A>
  where
    F: Flavor,
    M: Wire<F>,
    T: PartialDecode<'de, F, M, A>,
    A: Allocator + Clone,
  {
    fn partial_decode(
      r: &mut F::Reader<'de>,
      sel: &M::Selector,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<Self, DecodeError> {
      let one = |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>| T::partial_decode(r, sel, cx);
      <Self as ReadList<'de, F, M, T, A>>::read(r, T::null, one, cx)
    }

    fn partial_merge(
      self,
      r: &mut F::Reader<'de>,
      sel: &M::Selector,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let more = <Self as PartialDecode<'de, F, ListMarker<M>, A>>::partial_decode(r, sel, cx)?;
      add(self, more, at, cx.budget())
    }
  }

  impl<'a, F: Flavor, M: Wire<F>, R, A: Allocator + Clone> ReadList<'a, F, M, R, A> for Vec<R, A> {
    fn read(
      r: &mut F::Reader<'a>,
      null: impl Fn(usize, &mut DecodeCx<'_, F, A>) -> Result<Option<R>, DecodeError>,
      one: impl FnMut(&mut F::Reader<'a>, &mut DecodeCx<'_, F, A>) -> Result<R, DecodeError>,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<Self, DecodeError> {
      let mut items = cx.budget().list();
      F::read_list::<M, _, _>(r, &mut Each::new(null, one, &mut items), cx)?;
      Ok(items)
    }
  }

  /// `A` is the allocator that the list lies in, and `B` that of the copy.
  impl<F, T, R, A, B> IntoOwnedList<F, T, B> for Vec<R, A>
  where
    F: Flavor,
    R: IntoOwnedShape<F, T, B>,
    A: Allocator,
  {
    fn len(&self) -> usize {
      Vec::len(self)
    }

    fn each_owned(
      &self,
      cx: &mut DecodeCx<'_, F, B>,
      mut push: impl FnMut(T) -> Result<(), DecodeError>,
    ) -> Result<(), DecodeError> {
      self.iter().try_for_each(|r| push(r.to_owned_shape(cx)?))
    }
  }

  /// From any borrowed list of elements that become `T`: a `Vec` of them, or a view of numbers.
  impl<F, T, L, A> IntoOwnedShape<F, Vec<T, A>, A> for L
  where
    F: Flavor,
    L: IntoOwnedList<F, T, A>,
    A: Allocator + Clone,
  {
    fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F, A>) -> Result<Vec<T, A>, DecodeError> {
      let count = <L as IntoOwnedList<F, T, A>>::len(self);
      let mut items = cx.budget().list();
      cx.budget().make_exact_room(&mut items, count, 0)?;
      <L as IntoOwnedList<F, T, A>>::each_owned(self, cx, |item| push(&mut items, item, 0))?;
      Ok(items)
    }
  }

  /// The borrowed shapes of a list container `$ty`, read under `$alloc`: each borrows as
  /// `T::ListRef` and `T::PartialListRef`.
  macro_rules! list_shape {
    ([$($generics:tt)*] $ty:ty, $alloc:ty, [$($bound:tt)*]) => {
      impl<F: $crate::flavor::Flavor, T: $crate::shape::Shape<F, $alloc> $($generics)*>
        $crate::shape::Shape<F, $alloc> for $ty
      where
        $($bound)*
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
        $crate::shape::list::vec_lists!($alloc);
        $crate::shape::list::one_form!(F, $alloc);

        fn decode_ref<'a>(
          r: &mut F::Reader<'a>,
          cx: &mut $crate::context::DecodeCx<'_, F, $alloc>,
        ) -> ::core::result::Result<Self::Ref<'a>, $crate::error::DecodeError>
        where
          Self: 'a,
        {
          <T::ListRef<'a> as $crate::codec::ReadList<
            'a,
            F,
            <T as $crate::shape::Encodable<F>>::Element,
            T::Ref<'a>,
            $alloc,
          >>::read(r, T::null_ref, T::decode_ref_element, cx)
        }

        fn decode_partial_ref<'a>(
          r: &mut F::Reader<'a>,
          sel: &T::Selector,
          cx: &mut $crate::context::DecodeCx<'_, F, $alloc>,
        ) -> ::core::result::Result<Self::PartialRefValue<'a>, $crate::error::DecodeError>
        where
          Self: 'a,
        {
          <T::PartialListRef<'a> as $crate::codec::ReadList<
            'a,
            F,
            <T as $crate::shape::Encodable<F>>::Element,
            T::PartialRef<'a>,
            $alloc,
          >>::read(
            r,
            T::null_partial_ref,
            |r, cx| T::decode_partial_ref_element(r, sel, cx),
            cx,
          )
        }
      }
    };
  }
  pub(crate) use list_shape;

  list_shape!([, A: Allocator + Clone] Vec<T, A>, A, []);
}
