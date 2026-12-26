/// What points to a `T` says what `T` says, and is written as `T` is. `$alloc` is the parameter for
/// its allocator, with a comma in front, where it has one.
macro_rules! points_to {
  ([$($alloc:tt)*] $ty:ty) => {
    impl<T: $crate::shape::Selectable + ?Sized $($alloc)*> $crate::shape::Selectable for $ty {
      type Selector = T::Selector;
      type Null = T::Null;
    }

    impl<F: $crate::flavor::Flavor, T: $crate::shape::Encodable<F> + ?Sized $($alloc)*>
      $crate::shape::Encodable<F> for $ty
    {
      type Value = <T as $crate::shape::Encodable<F>>::Value;
      type Single = <T as $crate::shape::Encodable<F>>::Single;
      type Element = <T as $crate::shape::Encodable<F>>::Element;
      const STREAM_ELEMENT: ::core::option::Option<F::WireType> =
        <T as $crate::shape::Encodable<F>>::STREAM_ELEMENT;
    }

    impl<
      F: $crate::flavor::Flavor,
      M: $crate::marker::Wire<F>,
      T: $crate::codec::Encode<F, M> + ?Sized $($alloc)*
    > $crate::codec::Encode<F, M> for $ty
    {
      #[inline]
      fn present(&self) -> bool {
        (**self).present()
      }

      #[inline]
      fn encoded_len(&self, cx: &mut $crate::context::SizeCx<'_, F>) -> usize {
        (**self).encoded_len(cx)
      }

      #[inline]
      fn encode(
        &self,
        out: &mut F::Writer<'_>,
        cx: &mut $crate::context::WriteCx<'_, F>,
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        (**self).encode(out, cx)
      }
    }

    impl<
      F: $crate::flavor::Flavor,
      M: $crate::marker::Wire<F>,
      T: $crate::codec::PartialEncode<F, M> + ?Sized $($alloc)*
    > $crate::codec::PartialEncode<F, M> for $ty
    {
      #[inline]
      fn partial_encoded_len(
        &self,
        sel: &M::Selector,
        cx: &mut $crate::context::SizeCx<'_, F>,
      ) -> usize {
        (**self).partial_encoded_len(sel, cx)
      }

      #[inline]
      fn partial_encode(
        &self,
        sel: &M::Selector,
        out: &mut F::Writer<'_>,
        cx: &mut $crate::context::WriteCx<'_, F>,
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        (**self).partial_encode(sel, out, cx)
      }
    }
  };
}
#[cfg(all(feature = "triomphe_0_1", target_has_atomic = "ptr"))]
pub(crate) use points_to;
points_to!([] & T);
points_to!([] &mut T);

#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) use owned::Counted;
#[cfg(all(
  feature = "triomphe_0_1",
  any(feature = "std", feature = "alloc"),
  target_has_atomic = "ptr"
))]
pub(crate) use owned::borrows_behind_a_box;

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  #[cfg(target_has_atomic = "ptr")]
  use std::sync::Arc;
  use std::{boxed::Box, rc::Rc};

  use crate::{
    alloc::{Allocator, Global, boxed},
    codec::{Decode, PartialDecode},
    context::DecodeCx,
    error::{CompleteError, DecodeError, Edited},
    flavor::Flavor,
    limits::Budget,
    marker::Wire,
    shape::{Complete, IntoOwnedShape, Keep, OwnedShape},
  };

  /// What an `Rc` and an `Arc` allocate: the count of what owns the value, that of what refers to it,
  /// and the value.
  pub(crate) type Counted<T> = ([usize; 2], T);

  points_to!([, A: Allocator] Box<T, A>);
  points_to!([] Rc<T>);
  #[cfg(target_has_atomic = "ptr")]
  points_to!([] Arc<T>);

  impl<S, R: Keep<S>, A: Allocator> Keep<S> for Box<R, A> {
    fn keep(&mut self, sel: &S) -> Result<(), Edited> {
      (**self).keep(sel)
    }
  }

  impl<T: OwnedShape, A: Allocator> OwnedShape for Box<T, A> {
    type Partial = Box<T::Partial, A>;
    type PartialValue = Box<T::PartialValue, A>;
  }

  /// The new value stands in the memory of the old one where the two are laid out alike.
  impl<T: Complete<A>, A: Allocator + Clone> Complete<A> for Box<T, A> {
    fn absent(budget: &mut Budget<A>) -> Result<Option<Self>, CompleteError> {
      let Some(value) = T::absent(budget)? else {
        return Ok(None);
      };
      budget.charge_growth::<(), T>(1)?;
      Ok(Some(boxed::boxed(value, budget.allocator().clone())?))
    }

    fn into_partial(self, budget: &mut Budget<A>) -> Result<Self::Partial, CompleteError> {
      budget.charge_growth::<T, T::Partial>(1)?;
      let (value, room) = Box::take(self);
      Ok(boxed::refilled(room, value.into_partial(budget)?)?)
    }

    fn into_partial_value(
      self,
      budget: &mut Budget<A>,
    ) -> Result<Option<Self::PartialValue>, CompleteError> {
      let (value, room) = Box::take(self);
      // A null keeps no box, so the value is asked first.
      let Some(value) = value.into_partial_value(budget)? else {
        return Ok(None);
      };
      budget.charge_growth::<T, T::PartialValue>(1)?;
      Ok(Some(boxed::refilled(room, value)?))
    }

    fn complete(partial: Self::Partial, budget: &mut Budget<A>) -> Result<Self, CompleteError> {
      budget.charge_growth::<T::Partial, T>(1)?;
      let (value, room) = Box::take(partial);
      Ok(boxed::refilled(room, T::complete(value, budget)?)?)
    }

    fn complete_value(
      partial: Self::PartialValue,
      budget: &mut Budget<A>,
    ) -> Result<Self, CompleteError> {
      budget.charge_growth::<T::PartialValue, T>(1)?;
      let (value, room) = Box::take(partial);
      Ok(boxed::refilled(room, T::complete_value(value, budget)?)?)
    }
  }

  impl<'de, F, M, T, A> Decode<'de, F, M, A> for Box<T, A>
  where
    F: Flavor,
    M: Wire<F>,
    T: Decode<'de, F, M, A>,
    A: Allocator + Clone,
  {
    fn null(at: usize, cx: &mut DecodeCx<'_, F, A>) -> Result<Option<Self>, DecodeError> {
      let Some(null) = T::null(at, cx)? else {
        return Ok(None);
      };
      cx.charge_pointee::<T>(at)?;
      cx.budget().boxed(null, at).map(Some)
    }

    fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      cx.charge_pointee::<T>(at)?;
      let value = T::decode(r, cx)?;
      cx.budget().boxed(value, at)
    }

    /// In the same box, so that it takes no memory however often it comes.
    fn merge(
      self,
      r: &mut F::Reader<'de>,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<Self, DecodeError> {
      let (value, room) = Box::take(self);
      Ok(Box::write(room, T::merge(value, r, cx)?))
    }
  }

  impl<'de, F, M, T, A> PartialDecode<'de, F, M, A> for Box<T, A>
  where
    F: Flavor,
    M: Wire<F>,
    T: PartialDecode<'de, F, M, A>,
    A: Allocator + Clone,
  {
    fn null(at: usize, cx: &mut DecodeCx<'_, F, A>) -> Result<Option<Self>, DecodeError> {
      let Some(null) = T::null(at, cx)? else {
        return Ok(None);
      };
      cx.charge_pointee::<T>(at)?;
      cx.budget().boxed(null, at).map(Some)
    }

    fn partial_decode(
      r: &mut F::Reader<'de>,
      sel: &M::Selector,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      cx.charge_pointee::<T>(at)?;
      let value = T::partial_decode(r, sel, cx)?;
      cx.budget().boxed(value, at)
    }

    /// In the same box, as [`Decode::merge`] does it.
    fn partial_merge(
      self,
      r: &mut F::Reader<'de>,
      sel: &M::Selector,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<Self, DecodeError> {
      let (value, room) = Box::take(self);
      Ok(Box::write(room, T::partial_merge(value, r, sel, cx)?))
    }
  }

  /// `A` is the allocator that the borrowed value lies in, and `B` that of the copy.
  impl<F, T, R, A, B> IntoOwnedShape<F, Box<T, B>, B> for Box<R, A>
  where
    F: Flavor,
    R: IntoOwnedShape<F, T, B>,
    A: Allocator,
    B: Allocator + Clone,
  {
    fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F, B>) -> Result<Box<T, B>, DecodeError> {
      cx.charge_copy(1, size_of::<T>())?;
      let value = (**self).to_owned_shape(cx)?;
      cx.budget().boxed(value, 0)
    }
  }

  /// The shapes that borrow, of the pointer `$ptr` to a `T` that is read under `$alloc`. Each
  /// stands behind a `Box`, whatever pointer the owned value has.
  macro_rules! borrows_behind_a_box {
    ([$($generics:tt)*] $ptr:ty, $alloc:ty, [$($bound:tt)*]) => {
      impl<F: $crate::flavor::Flavor, T: $crate::shape::Shape<F, $alloc> $($generics)*>
        $crate::shape::Shape<F, $alloc> for $ptr
      where
        $($bound)*
      {
        type Ref<'a>
          = ::std::boxed::Box<T::Ref<'a>, $alloc>
        where
          Self: 'a;
        type PartialRef<'a>
          = ::std::boxed::Box<T::PartialRef<'a>, $alloc>
        where
          Self: 'a;
        type PartialRefValue<'a>
          = ::std::boxed::Box<T::PartialRefValue<'a>, $alloc>
        where
          Self: 'a;
        $crate::shape::list::vec_lists!($alloc);

        fn null_ref<'a>(
          at: usize,
          cx: &mut $crate::context::DecodeCx<'_, F, $alloc>,
        ) -> ::core::result::Result<::core::option::Option<Self::Ref<'a>>, $crate::error::DecodeError>
        where
          Self: 'a,
        {
          let Some(null) = T::null_ref(at, cx)? else {
            return Ok(None);
          };
          cx.charge_pointee::<T::Ref<'a>>(at)?;
          cx.budget().boxed(null, at).map(Some)
        }

        fn null_partial_ref<'a>(
          at: usize,
          cx: &mut $crate::context::DecodeCx<'_, F, $alloc>,
        ) -> ::core::result::Result<::core::option::Option<Self::PartialRef<'a>>, $crate::error::DecodeError>
        where
          Self: 'a,
        {
          let Some(null) = T::null_partial_ref(at, cx)? else {
            return Ok(None);
          };
          cx.charge_pointee::<T::PartialRef<'a>>(at)?;
          cx.budget().boxed(null, at).map(Some)
        }

        fn decode_ref<'a>(
          r: &mut F::Reader<'a>,
          cx: &mut $crate::context::DecodeCx<'_, F, $alloc>,
        ) -> ::core::result::Result<Self::Ref<'a>, $crate::error::DecodeError>
        where
          Self: 'a,
        {
          let at = F::offset(r);
          cx.charge_pointee::<T::Ref<'a>>(at)?;
          let value = T::decode_ref(r, cx)?;
          cx.budget().boxed(value, at)
        }

        fn decode_ref_element<'a>(
          r: &mut F::Reader<'a>,
          cx: &mut $crate::context::DecodeCx<'_, F, $alloc>,
        ) -> ::core::result::Result<Self::Ref<'a>, $crate::error::DecodeError>
        where
          Self: 'a,
        {
          let at = F::offset(r);
          cx.charge_pointee::<T::Ref<'a>>(at)?;
          let value = T::decode_ref_element(r, cx)?;
          cx.budget().boxed(value, at)
        }

        fn decode_partial_ref<'a>(
          r: &mut F::Reader<'a>,
          sel: &T::Selector,
          cx: &mut $crate::context::DecodeCx<'_, F, $alloc>,
        ) -> ::core::result::Result<Self::PartialRefValue<'a>, $crate::error::DecodeError>
        where
          Self: 'a,
        {
          let at = F::offset(r);
          cx.charge_pointee::<T::PartialRefValue<'a>>(at)?;
          let value = T::decode_partial_ref(r, sel, cx)?;
          cx.budget().boxed(value, at)
        }

        fn decode_partial_ref_single<'a>(
          r: &mut F::Reader<'a>,
          sel: &T::Selector,
          cx: &mut $crate::context::DecodeCx<'_, F, $alloc>,
        ) -> ::core::result::Result<Self::PartialRef<'a>, $crate::error::DecodeError>
        where
          Self: 'a,
        {
          let at = F::offset(r);
          cx.charge_pointee::<T::PartialRef<'a>>(at)?;
          let value = T::decode_partial_ref_single(r, sel, cx)?;
          cx.budget().boxed(value, at)
        }

        fn decode_partial_ref_element<'a>(
          r: &mut F::Reader<'a>,
          sel: &T::Selector,
          cx: &mut $crate::context::DecodeCx<'_, F, $alloc>,
        ) -> ::core::result::Result<Self::PartialRef<'a>, $crate::error::DecodeError>
        where
          Self: 'a,
        {
          let at = F::offset(r);
          cx.charge_pointee::<T::PartialRef<'a>>(at)?;
          let value = T::decode_partial_ref_element(r, sel, cx)?;
          cx.budget().boxed(value, at)
        }
      }
    };
  }
  #[cfg(all(feature = "triomphe_0_1", target_has_atomic = "ptr"))]
  pub(crate) use borrows_behind_a_box;
  borrows_behind_a_box!([, A: Allocator + Clone] Box<T, A>, A, []);

  /// `Rc` and `Arc` cannot give away what they point to, so `T` and its partial shapes have to be
  /// `Clone`, though what was just read is never shared.
  ///
  /// They take their memory from the default allocator alone, and std has no function for them that
  /// could say that there is none.
  macro_rules! shared_pointer {
    ($ptr:ident) => {
      impl<S, R: Keep<S> + Clone> Keep<S> for $ptr<R> {
        fn keep(&mut self, sel: &S) -> Result<(), Edited> {
          $ptr::make_mut(self).keep(sel)
        }
      }

      impl<T> OwnedShape for $ptr<T>
      where
        T: OwnedShape + Clone,
        T::Partial: Clone,
        T::PartialValue: Clone,
      {
        type Partial = $ptr<T::Partial>;
        type PartialValue = $ptr<T::PartialValue>;
      }

      impl<T> Complete for $ptr<T>
      where
        T: Complete + Clone,
        T::Partial: Clone,
        T::PartialValue: Clone,
      {
        fn absent(budget: &mut Budget) -> Result<Option<Self>, CompleteError> {
          let Some(value) = T::absent(budget)? else {
            return Ok(None);
          };
          budget.charge_growth::<(), Counted<T>>(1)?;
          Ok(Some($ptr::new(value)))
        }

        fn into_partial(self, budget: &mut Budget) -> Result<Self::Partial, CompleteError> {
          budget.charge_growth::<Counted<T>, Counted<T::Partial>>(1)?;
          T::into_partial($ptr::unwrap_or_clone(self), budget).map($ptr::new)
        }

        fn into_partial_value(
          self,
          budget: &mut Budget,
        ) -> Result<Option<Self::PartialValue>, CompleteError> {
          let Some(value) = T::into_partial_value($ptr::unwrap_or_clone(self), budget)? else {
            return Ok(None);
          };
          budget.charge_growth::<Counted<T>, Counted<T::PartialValue>>(1)?;
          Ok(Some($ptr::new(value)))
        }

        fn complete(partial: Self::Partial, budget: &mut Budget) -> Result<Self, CompleteError> {
          budget.charge_growth::<Counted<T::Partial>, Counted<T>>(1)?;
          T::complete($ptr::unwrap_or_clone(partial), budget).map($ptr::new)
        }

        fn complete_value(
          partial: Self::PartialValue,
          budget: &mut Budget,
        ) -> Result<Self, CompleteError> {
          budget.charge_growth::<Counted<T::PartialValue>, Counted<T>>(1)?;
          T::complete_value($ptr::unwrap_or_clone(partial), budget).map($ptr::new)
        }
      }

      impl<'de, F: Flavor, M: Wire<F>, T: Decode<'de, F, M> + Clone> Decode<'de, F, M> for $ptr<T> {
        fn null(at: usize, cx: &mut DecodeCx<'_, F>) -> Result<Option<Self>, DecodeError> {
          let Some(null) = T::null(at, cx)? else {
            return Ok(None);
          };
          cx.charge_pointee::<Counted<T>>(at)?;
          Ok(Some($ptr::new(null)))
        }

        fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
          cx.charge_pointee::<Counted<T>>(F::offset(r))?;
          T::decode(r, cx).map($ptr::new)
        }

        fn merge(
          self,
          r: &mut F::Reader<'de>,
          cx: &mut DecodeCx<'_, F>,
        ) -> Result<Self, DecodeError> {
          T::merge($ptr::unwrap_or_clone(self), r, cx).map($ptr::new)
        }
      }

      impl<'de, F, M, T> PartialDecode<'de, F, M> for $ptr<T>
      where
        F: Flavor,
        M: Wire<F>,
        T: PartialDecode<'de, F, M> + Clone,
      {
        fn null(at: usize, cx: &mut DecodeCx<'_, F>) -> Result<Option<Self>, DecodeError> {
          let Some(null) = T::null(at, cx)? else {
            return Ok(None);
          };
          cx.charge_pointee::<Counted<T>>(at)?;
          Ok(Some($ptr::new(null)))
        }

        fn partial_decode(
          r: &mut F::Reader<'de>,
          sel: &M::Selector,
          cx: &mut DecodeCx<'_, F>,
        ) -> Result<Self, DecodeError> {
          cx.charge_pointee::<Counted<T>>(F::offset(r))?;
          T::partial_decode(r, sel, cx).map($ptr::new)
        }

        fn partial_merge(
          self,
          r: &mut F::Reader<'de>,
          sel: &M::Selector,
          cx: &mut DecodeCx<'_, F>,
        ) -> Result<Self, DecodeError> {
          T::partial_merge($ptr::unwrap_or_clone(self), r, sel, cx).map($ptr::new)
        }
      }

      impl<F, T, R, A> IntoOwnedShape<F, $ptr<T>> for Box<R, A>
      where
        F: Flavor,
        R: IntoOwnedShape<F, T>,
        A: Allocator,
      {
        fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<$ptr<T>, DecodeError> {
          cx.charge_copy(1, size_of::<Counted<T>>())?;
          (**self).to_owned_shape(cx).map($ptr::new)
        }
      }

      borrows_behind_a_box!([] $ptr<T>, Global, [
        T: Clone,
        <T as OwnedShape>::Partial: Clone,
        <T as OwnedShape>::PartialValue: Clone,
      ]);
    };
  }
  shared_pointer!(Rc);
  #[cfg(target_has_atomic = "ptr")]
  shared_pointer!(Arc);
}
