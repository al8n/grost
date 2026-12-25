use crate::{
  codec::{Encode, PartialEncode},
  context::{SizeCx, WriteCx},
  error::EncodeError,
  flavor::Flavor,
  marker::Wire,
  shape::{Encodable, Selectable},
};

/// What points to a `T` says what `T` says, and is written as `T` is.
macro_rules! points_to {
  ($($ty:ty),*) => {$(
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

    impl<F: Flavor, M: Wire<F>, T: Encode<F, M> + ?Sized> Encode<F, M> for $ty {
      #[inline]
      fn present(&self) -> bool {
        (**self).present()
      }

      #[inline]
      fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
        (**self).encoded_len(cx)
      }

      #[inline]
      fn encode(
        &self,
        out: &mut F::Writer<'_>,
        cx: &mut WriteCx<'_, F>,
      ) -> Result<(), EncodeError> {
        (**self).encode(out, cx)
      }
    }

    impl<F: Flavor, M: Wire<F>, T: PartialEncode<F, M> + ?Sized> PartialEncode<F, M> for $ty {
      #[inline]
      fn partial_encoded_len(&self, sel: &M::Selector, cx: &mut SizeCx<'_, F>) -> usize {
        (**self).partial_encoded_len(sel, cx)
      }

      #[inline]
      fn partial_encode(
        &self,
        sel: &M::Selector,
        out: &mut F::Writer<'_>,
        cx: &mut WriteCx<'_, F>,
      ) -> Result<(), EncodeError> {
        (**self).partial_encode(sel, out, cx)
      }
    }
  )*};
}
points_to!(&T, &mut T);

#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) use owned::Counted;

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  #[cfg(target_has_atomic = "ptr")]
  use std::sync::Arc;
  use std::{boxed::Box, rc::Rc};

  use super::*;
  use crate::{
    codec::{Decode, PartialDecode},
    context::DecodeCx,
    error::{CompleteError, DecodeError, Edited},
    limits::Budget,
    shape::{Complete, IntoOwnedShape, Keep, OwnedShape, Shape, list::vec_lists},
  };

  /// What a `Box` allocates.
  type Alone<T> = T;

  /// What an `Rc` and an `Arc` allocate: the count of what owns the value, that of what refers to it,
  /// and the value.
  pub(crate) type Counted<T> = ([usize; 2], T);

  points_to!(Box<T>, Rc<T>);
  #[cfg(target_has_atomic = "ptr")]
  points_to!(Arc<T>);

  impl<S, R: Keep<S>> Keep<S> for Box<R> {
    fn keep(&mut self, sel: &S) -> Result<(), Edited> {
      (**self).keep(sel)
    }
  }

  impl<T: OwnedShape> OwnedShape for Box<T> {
    type Partial = Box<T::Partial>;
    type PartialValue = Box<T::PartialValue>;
  }

  impl<T: Complete> Complete for Box<T> {
    fn absent(budget: &mut Budget) -> Result<Option<Self>, CompleteError> {
      let Some(value) = T::absent(budget)? else {
        return Ok(None);
      };
      budget.charge_growth::<(), T>(1)?;
      Ok(Some(Box::new(value)))
    }

    fn into_partial(self, budget: &mut Budget) -> Result<Self::Partial, CompleteError> {
      budget.charge_growth::<T, T::Partial>(1)?;
      T::into_partial(*self, budget).map(Box::new)
    }

    fn into_partial_value(
      self,
      budget: &mut Budget,
    ) -> Result<Option<Self::PartialValue>, CompleteError> {
      // A null makes no box, so the value is asked first.
      let Some(value) = T::into_partial_value(*self, budget)? else {
        return Ok(None);
      };
      budget.charge_growth::<T, T::PartialValue>(1)?;
      Ok(Some(Box::new(value)))
    }

    fn complete(partial: Self::Partial, budget: &mut Budget) -> Result<Self, CompleteError> {
      budget.charge_growth::<T::Partial, T>(1)?;
      T::complete(*partial, budget).map(Box::new)
    }

    fn complete_value(
      partial: Self::PartialValue,
      budget: &mut Budget,
    ) -> Result<Self, CompleteError> {
      budget.charge_growth::<T::PartialValue, T>(1)?;
      T::complete_value(*partial, budget).map(Box::new)
    }
  }

  /// `Rc` and `Arc` cannot give away what they point to, so `T` and its partial shapes have to be
  /// `Clone`.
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
    };
  }
  shared_pointer!(Rc);
  #[cfg(target_has_atomic = "ptr")]
  shared_pointer!(Arc);

  /// What reads a pointer. A borrowed value stands behind a `Box`, whatever pointer its owned form
  /// has. An owned one is what `$ptr` allocates, a `$held`.
  ///
  /// `$pointee` takes the value out of the pointer `$this`, so that a second record can be read into
  /// it. `Rc` and `Arc` need the `$clone` for that, though what was just read is never shared.
  macro_rules! pointer {
    ($ptr:ident of $held:ident [$($clone:tt)*] |$this:ident| $pointee:expr, [$($bound:tt)*]) => {
      impl<'de, F: Flavor, M: Wire<F>, T: Decode<'de, F, M> $($clone)*> Decode<'de, F, M>
        for $ptr<T>
      {
        fn null(at: usize, cx: &mut DecodeCx<'_, F>) -> Result<Option<Self>, DecodeError> {
          let Some(null) = T::null(at, cx)? else {
            return Ok(None);
          };
          cx.charge_pointee::<$held<T>>(at)?;
          Ok(Some($ptr::new(null)))
        }

        fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
          cx.charge_pointee::<$held<T>>(F::offset(r))?;
          T::decode(r, cx).map($ptr::new)
        }

        fn merge(
          self,
          r: &mut F::Reader<'de>,
          cx: &mut DecodeCx<'_, F>,
        ) -> Result<Self, DecodeError> {
          let $this = self;
          T::merge($pointee, r, cx).map($ptr::new)
        }
      }

      impl<'de, F: Flavor, M: Wire<F>, T: PartialDecode<'de, F, M> $($clone)*>
        PartialDecode<'de, F, M> for $ptr<T>
      {
        fn null(at: usize, cx: &mut DecodeCx<'_, F>) -> Result<Option<Self>, DecodeError> {
          let Some(null) = T::null(at, cx)? else {
            return Ok(None);
          };
          cx.charge_pointee::<$held<T>>(at)?;
          Ok(Some($ptr::new(null)))
        }

        fn partial_decode(
          r: &mut F::Reader<'de>,
          sel: &M::Selector,
          cx: &mut DecodeCx<'_, F>,
        ) -> Result<Self, DecodeError> {
          cx.charge_pointee::<$held<T>>(F::offset(r))?;
          T::partial_decode(r, sel, cx).map($ptr::new)
        }

        fn partial_merge(
          self,
          r: &mut F::Reader<'de>,
          sel: &M::Selector,
          cx: &mut DecodeCx<'_, F>,
        ) -> Result<Self, DecodeError> {
          let $this = self;
          T::partial_merge($pointee, r, sel, cx).map($ptr::new)
        }
      }

      impl<F: Flavor, T, R: IntoOwnedShape<F, T>> IntoOwnedShape<F, $ptr<T>> for Box<R> {
        fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<$ptr<T>, DecodeError> {
          cx.charge_copy(1, size_of::<$held<T>>())?;
          (**self).to_owned_shape(cx).map($ptr::new)
        }
      }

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

        fn null_ref<'a>(
          at: usize,
          cx: &mut DecodeCx<'_, F>,
        ) -> Result<Option<Self::Ref<'a>>, DecodeError>
        where
          Self: 'a,
        {
          let Some(null) = T::null_ref(at, cx)? else {
            return Ok(None);
          };
          cx.charge_pointee::<T::Ref<'a>>(at)?;
          Ok(Some(Box::new(null)))
        }

        fn null_partial_ref<'a>(
          at: usize,
          cx: &mut DecodeCx<'_, F>,
        ) -> Result<Option<Self::PartialRef<'a>>, DecodeError>
        where
          Self: 'a,
        {
          let Some(null) = T::null_partial_ref(at, cx)? else {
            return Ok(None);
          };
          cx.charge_pointee::<T::PartialRef<'a>>(at)?;
          Ok(Some(Box::new(null)))
        }

        fn decode_ref<'a>(
          r: &mut F::Reader<'a>,
          cx: &mut DecodeCx<'_, F>,
        ) -> Result<Self::Ref<'a>, DecodeError>
        where
          Self: 'a,
        {
          cx.charge_pointee::<T::Ref<'a>>(F::offset(r))?;
          T::decode_ref(r, cx).map(Box::new)
        }

        fn decode_ref_element<'a>(
          r: &mut F::Reader<'a>,
          cx: &mut DecodeCx<'_, F>,
        ) -> Result<Self::Ref<'a>, DecodeError>
        where
          Self: 'a,
        {
          cx.charge_pointee::<T::Ref<'a>>(F::offset(r))?;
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
          cx.charge_pointee::<T::PartialRefValue<'a>>(F::offset(r))?;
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
          cx.charge_pointee::<T::PartialRef<'a>>(F::offset(r))?;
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
          cx.charge_pointee::<T::PartialRef<'a>>(F::offset(r))?;
          T::decode_partial_ref_element(r, sel, cx).map(Box::new)
        }
      }
    };
  }
  pointer!(Box of Alone [] |this| *this, []);
  pointer!(Rc of Counted [+ Clone] |this| Rc::unwrap_or_clone(this), [
    T: Clone,
    <T as OwnedShape>::Partial: Clone,
    <T as OwnedShape>::PartialValue: Clone,
  ]);
  #[cfg(target_has_atomic = "ptr")]
  pointer!(Arc of Counted [+ Clone] |this| Arc::unwrap_or_clone(this), [
    T: Clone,
    <T as OwnedShape>::Partial: Clone,
    <T as OwnedShape>::PartialValue: Clone,
  ]);
}
