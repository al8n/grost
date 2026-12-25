//! `packvec::Vec<T, S, A>` as a list container under `list(..)`.
//!
//! Without a label, `packvec::Vec<u8, S, A>` is bytes, so `packvec::Vec<T, S, A>` has no
//! `Encodable` or `Shape` for any other element type: a field that holds one names `list(..)`.
//!
//! A shared handle cannot be edited in place, so its partial shape can only be itself. Its
//! `OwnedShape`, `Complete` and `Keep` impls therefore hold for leaf elements alone; a list of
//! messages uses `Vec<T, A>` instead.

use packvec::InlineSize;

use crate::{
  alloc::Allocator,
  codec::{EachRef, Encode, PartialEncode, Select, Whole},
  context::{SizeCx, WriteCx},
  error::{CompleteError, Edited, EncodeError},
  flavor::Flavor,
  limits::Budget,
  marker::{ListMarker, Wire},
  shape::{Complete, Keep, Never, OwnedShape, Selectable},
};

impl<T: Selectable, S: InlineSize, A: Allocator> Selectable for packvec::Vec<T, S, A> {
  type Selector = T::Selector;
  type Null = Never;
}

/// A shared handle cannot be changed in place, so its partial shape can only be itself. Its
/// elements therefore have to be leaves, whose own partial shape is themselves: a list of messages
/// uses `Vec<T, A>` instead.
impl<T, S: InlineSize, A: Allocator> OwnedShape for packvec::Vec<T, S, A>
where
  T: OwnedShape<Partial = T> + Selectable<Selector = ()>,
{
  type Partial = Self;
  type PartialValue = Self;
}

/// A shared handle of leaves is its own partial shape, so turning it into a part or back takes no
/// memory and holds in every build. `A` is the allocator of the handle itself. For elements that
/// have a partial shape of their own, such as messages, use `Vec<T, A>`.
impl<T, S: InlineSize, A: Allocator> Complete<A> for packvec::Vec<T, S, A>
where
  T: OwnedShape<Partial = T> + Selectable<Selector = ()>,
{
  #[inline]
  fn into_partial(self, _: &mut Budget<A>) -> Result<Self, CompleteError> {
    Ok(self)
  }

  #[inline]
  fn into_partial_value(self, _: &mut Budget<A>) -> Result<Option<Self>, CompleteError> {
    Ok(Some(self))
  }

  #[inline]
  fn complete(partial: Self, _: &mut Budget<A>) -> Result<Self, CompleteError> {
    Ok(partial)
  }

  #[inline]
  fn complete_value(partial: Self, _: &mut Budget<A>) -> Result<Self, CompleteError> {
    Ok(partial)
  }

  crate::__leaf_lists!(A);
}

/// A shared handle of leaves has nothing inside it to narrow, so keeping it is a no-op.
impl<T, S: InlineSize, A: Allocator> Keep<()> for packvec::Vec<T, S, A>
where
  T: OwnedShape<Partial = T> + Selectable<Selector = ()>,
{
  #[inline]
  fn keep(&mut self, _: &()) -> Result<(), Edited> {
    Ok(())
  }
}

impl<F: Flavor, M: Wire<F>, T: Encode<F, M>, S: InlineSize, A: Allocator> Encode<F, ListMarker<M>>
  for packvec::Vec<T, S, A>
{
  fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    F::list_len::<M, T, _, _>(self.iter(), &Whole, cx)
  }

  fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    F::write_list::<M, T, _, _>(self.iter(), &Whole, out, cx)
  }
}

impl<F: Flavor, M: Wire<F>, T: PartialEncode<F, M>, S: InlineSize, A: Allocator>
  PartialEncode<F, ListMarker<M>> for packvec::Vec<T, S, A>
{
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

impl<T, S: InlineSize, A: Allocator> EachRef<T> for packvec::Vec<T, S, A> {
  #[inline]
  fn each<X>(&self, f: impl FnMut(&T) -> Result<(), X>) -> Result<(), X> {
    self.iter().try_for_each(f)
  }
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
mod owned {
  use std::vec::Vec;

  use packvec::ConversionErrorKind;

  use super::*;
  use crate::{
    codec::{Decode, Each, Grow, PartialDecode, Put},
    context::DecodeCx,
    error::{DecodeError, DecodeErrorKind, Rejected},
    groto::Groto,
    numbers::{NumberItem, Numbers},
    shape::{IntoOwnedList, IntoOwnedShape, list::push},
  };

  /// Local mirror of packvec's private shared-vector header layout (strong count, base pointer,
  /// length, capacity, and allocator) used to charge and reserve header room alongside elements.
  #[repr(C)]
  struct Header<T, A> {
    _strong: usize,
    _base: *const T,
    _len: usize,
    _capacity: usize,
    _alloc: A,
  }

  /// Spare slots of `T` that always hold an aligned [`Header`] at the tail of a `Vec<T, A>`.
  ///
  /// Because `packvec` 0.2 does not expose its shared-vector header layout publicly, this estimate
  /// mirrors that private struct directly. If a future `packvec` release grows the header (in size
  /// or alignment), `header_room` underestimates the spare tail capacity: `try_from_shared_vec`
  /// then cannot place the header in the vector's tail and falls back to a second allocation request
  /// that was not reserved up front, which can also fail with a spurious `OutOfMemory` under a
  /// tight arena. Conversely, if the header shrinks, `header_room` over-reserves and over-charges
  /// the memory limit, which can cause a spurious `MemoryLimit` or `OutOfMemory` refusal.
  ///
  /// The integration test `packvec_header_room_one_request_per_alignment` checks that decoding a
  /// `packvec::Vec<T, S, A>` list makes exactly one allocation request for elements of each
  /// alignment so header growth in a newer `packvec` turns that test red.
  const fn header_room<T, A>() -> usize {
    if size_of::<T>() == 0 {
      return 0;
    }
    let padding = align_of::<Header<T, A>>().saturating_sub(align_of::<T>());
    (size_of::<Header<T, A>>() + padding).div_ceil(size_of::<T>())
  }

  /// Sink that reserves elements and [`Header`] room together while still refusing more elements
  /// than a counted flavor promised.
  struct PackedPut<'a, T, A: Allocator> {
    items: &'a mut Vec<T, A>,
    limit: Option<usize>,
  }

  impl<T, A: Allocator> Put<T> for PackedPut<'_, T, A> {
    #[inline]
    fn reserve<B>(
      &mut self,
      n: usize,
      at: usize,
      budget: &mut Budget<B>,
    ) -> Result<(), DecodeError> {
      self.limit = Some(n);
      if n == 0 || size_of::<T>() == 0 {
        return Ok(());
      }
      let room = n
        .checked_add(header_room::<T, A>())
        .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
      budget.make_exact_room(self.items, room, at)
    }

    #[inline]
    fn room_for<B>(&mut self, _: &T, at: usize, budget: &mut Budget<B>) -> Result<(), DecodeError> {
      budget.make_room(self.items, 1, at)
    }

    #[inline]
    fn put(&mut self, item: T, at: usize) -> Result<(), DecodeError> {
      if self.limit.is_some_and(|limit| self.items.len() >= limit) {
        return Err(DecodeError::new(DecodeErrorKind::LengthMismatch, at));
      }
      push(self.items, item, at)
    }
  }

  /// Turns `items` into a shared handle, charging and reserving [`Header`] room if it is not yet
  /// present. `header_paid` is `true` when an earlier non-empty handle already paid for one
  /// zero-sized element header.
  fn finish<T: Send + Sync, S: InlineSize, A: Allocator + Clone>(
    mut items: Vec<T, A>,
    header_paid: bool,
    at: usize,
    budget: &mut Budget<A>,
  ) -> Result<packvec::Vec<T, S, A>, DecodeError> {
    if items.is_empty() {
      return Ok(packvec::Vec::new_in(budget.allocator().clone()));
    }
    if size_of::<T>() == 0 {
      if !header_paid {
        budget.charge_elements(size_of::<Header<T, A>>(), 1, at)?;
      }
    } else {
      let need = header_room::<T, A>();
      let free = items.capacity() - items.len();
      if free < need {
        budget.charge_elements(need - free, size_of::<T>(), at)?;
        items
          .try_reserve_exact(need)
          .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))?;
      }
    }
    packvec::Vec::try_from_shared_vec(items).map_err(|error| {
      let kind = match error.kind() {
        ConversionErrorKind::AllocError => DecodeErrorKind::OutOfMemory,
        _ => DecodeErrorKind::Rejected(Rejected::new("longer than its type holds")),
      };
      DecodeError::new(kind, at)
    })
  }

  /// Unwraps a uniquely owned handle back into its backing vector without cloning.
  fn take_vec<T, S: InlineSize, A: Allocator + Clone>(
    value: packvec::Vec<T, S, A>,
    at: usize,
    budget: &Budget<A>,
  ) -> Result<Vec<T, A>, DecodeError> {
    value
      .try_into_vec_in(budget.allocator().clone())
      .map_err(|error| {
        let kind = match error.kind() {
          ConversionErrorKind::AllocError => DecodeErrorKind::OutOfMemory,
          _ => DecodeErrorKind::Rejected(Rejected::new("shared handle cannot be merged")),
        };
        DecodeError::new(kind, at)
      })
  }

  /// Appends `more` onto `list`, keeping spare room for the shared [`Header`].
  fn merge_vecs<T: Send + Sync, S: InlineSize, A: Allocator + Clone>(
    mut list: Vec<T, A>,
    mut more: Vec<T, A>,
    header_paid: bool,
    at: usize,
    budget: &mut Budget<A>,
  ) -> Result<packvec::Vec<T, S, A>, DecodeError> {
    if size_of::<T>() != 0 {
      let need = more
        .len()
        .checked_add(header_room::<T, A>())
        .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
      budget.make_room_beside(&mut list, need, more.capacity(), at)?;
    }
    list.append(&mut more);
    finish(list, header_paid, at, budget)
  }

  /// Reads one list into a `Vec<T, A>` with [`Header`] room already reserved when counted.
  fn read_vec<'de, F, M, T, A>(
    r: &mut F::Reader<'de>,
    null: impl Fn(usize, &mut DecodeCx<'_, F, A>) -> Result<Option<T>, DecodeError>,
    one: impl FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F, A>) -> Result<T, DecodeError>,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Vec<T, A>, DecodeError>
  where
    F: Flavor,
    M: Wire<F>,
    A: Allocator + Clone,
  {
    let mut items = cx.budget().list();
    let put = PackedPut {
      items: &mut items,
      limit: None,
    };
    F::read_list::<M, _, _>(r, &mut Each::new(null, one, put), cx)?;
    Ok(items)
  }

  impl<'de, F, M, T, S, A> Decode<'de, F, ListMarker<M>, A> for packvec::Vec<T, S, A>
  where
    F: Flavor,
    M: Wire<F>,
    T: Decode<'de, F, M, A> + Send + Sync,
    S: InlineSize,
    A: Allocator + Clone,
  {
    fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let items = read_vec::<F, M, T, A>(r, T::null, T::decode, cx)?;
      finish(items, false, at, cx.budget())
    }

    fn merge(
      self,
      r: &mut F::Reader<'de>,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let more = read_vec::<F, M, T, A>(r, T::null, T::decode, cx)?;
      if more.is_empty() {
        return Ok(self);
      }
      if self.is_empty() {
        return finish(more, false, at, cx.budget());
      }
      let list = take_vec(self, at, cx.budget())?;
      merge_vecs(list, more, true, at, cx.budget())
    }
  }

  impl<'de, F, M, T, S, A> PartialDecode<'de, F, ListMarker<M>, A> for packvec::Vec<T, S, A>
  where
    F: Flavor,
    M: Wire<F>,
    T: PartialDecode<'de, F, M, A> + Send + Sync,
    S: InlineSize,
    A: Allocator + Clone,
  {
    fn partial_decode(
      r: &mut F::Reader<'de>,
      sel: &M::Selector,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let one = |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>| T::partial_decode(r, sel, cx);
      let items = read_vec::<F, M, T, A>(r, T::null, one, cx)?;
      finish(items, false, at, cx.budget())
    }

    fn partial_merge(
      self,
      r: &mut F::Reader<'de>,
      sel: &M::Selector,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let one = |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>| T::partial_decode(r, sel, cx);
      let more = read_vec::<F, M, T, A>(r, T::null, one, cx)?;
      if more.is_empty() {
        return Ok(self);
      }
      if self.is_empty() {
        return finish(more, false, at, cx.budget());
      }
      let list = take_vec(self, at, cx.budget())?;
      merge_vecs(list, more, true, at, cx.budget())
    }
  }

  impl<'a, F, T, S, A> Grow<'a, F, T, A> for packvec::Vec<T, S, A>
  where
    F: Flavor,
    T: Send + Sync,
    S: InlineSize,
    A: Allocator + Clone,
  {
    fn grow(
      container: &mut Option<Self>,
      item: T,
      at: usize,
      _: F::Record<'a>,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<(), DecodeError> {
      let (mut items, header_paid) = match container.take() {
        Some(existing) if !existing.is_empty() => (take_vec(existing, at, cx.budget())?, true),
        _ => (cx.budget().list(), false),
      };
      if size_of::<T>() != 0 {
        let need = 1usize
          .checked_add(header_room::<T, A>())
          .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
        cx.budget().make_room(&mut items, need, at)?;
      }
      push(&mut items, item, at)?;
      *container = Some(finish(items, header_paid, at, cx.budget())?);
      Ok(())
    }

    fn join(
      self,
      more: Self,
      at: usize,
      _: F::Record<'a>,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<Self, DecodeError> {
      if more.is_empty() {
        return Ok(self);
      }
      if self.is_empty() {
        return Ok(more);
      }
      let list = take_vec(self, at, cx.budget())?;
      let more = take_vec(more, at, cx.budget())?;
      merge_vecs(list, more, true, at, cx.budget())
    }
  }

  fn from_owned_list<F, T, S, L, A>(
    source: &L,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<packvec::Vec<T, S, A>, DecodeError>
  where
    F: Flavor,
    T: Send + Sync,
    S: InlineSize,
    L: IntoOwnedList<F, T, A>,
    A: Allocator + Clone,
  {
    let count = source.len();
    if count == 0 {
      return Ok(packvec::Vec::new_in(cx.budget().allocator().clone()));
    }
    let mut items = cx.budget().list();
    let mut put = PackedPut {
      items: &mut items,
      limit: None,
    };
    put.reserve(count, 0, cx.budget())?;
    source.each_owned(cx, |item| put.put(item, 0))?;
    finish(items, false, 0, cx.budget())
  }

  impl<F, T, S, R, A, B> IntoOwnedShape<F, packvec::Vec<T, S, B>, B> for Vec<R, A>
  where
    F: Flavor,
    T: Send + Sync,
    S: InlineSize,
    R: IntoOwnedShape<F, T, B>,
    A: Allocator,
    B: Allocator + Clone,
  {
    fn to_owned_shape(
      &self,
      cx: &mut DecodeCx<'_, F, B>,
    ) -> Result<packvec::Vec<T, S, B>, DecodeError> {
      from_owned_list(self, cx)
    }
  }

  impl<E, S, A, B> IntoOwnedShape<Groto, packvec::Vec<E, S, B>, B> for Numbers<'_, E, A>
  where
    E: NumberItem + Send + Sync,
    S: InlineSize,
    A: Allocator,
    B: Allocator + Clone,
  {
    fn to_owned_shape(
      &self,
      cx: &mut DecodeCx<'_, Groto, B>,
    ) -> Result<packvec::Vec<E, S, B>, DecodeError> {
      from_owned_list(self, cx)
    }
  }

  #[cfg(test)]
  mod tests {
    use packvec::DefaultSize;

    use super::*;
    use crate::{
      codec::Elements,
      groto::{Context, Reader},
      shape::Encodable,
    };

    type Element = <u32 as Encodable<Groto>>::Element;

    #[test]
    fn packed_put_refuses_extra_elements() {
      let wrong = |at| Err(DecodeError::new(DecodeErrorKind::LengthMismatch, at));
      let context = Context::default();
      let mut cx = DecodeCx::<Groto>::new(&context);

      let mut items = Vec::new();
      let put = PackedPut {
        items: &mut items,
        limit: None,
      };
      let mut sink = Each::new(
        <u32 as Decode<'_, Groto, Element>>::null,
        <u32 as Decode<'_, Groto, Element>>::decode,
        put,
      );
      let mut r = Reader::new(&[1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0]);
      Elements::<Groto>::begin(&mut sink, Some(2), 0, &mut cx).unwrap();
      Elements::<Groto>::value(&mut sink, &mut r, &mut cx).unwrap();
      Elements::<Groto>::value(&mut sink, &mut r, &mut cx).unwrap();
      assert_eq!(
        Elements::<Groto>::value(&mut sink, &mut r, &mut cx),
        wrong(8)
      );

      let mut empty = Vec::new();
      let put = PackedPut {
        items: &mut empty,
        limit: None,
      };
      let mut sink = Each::new(
        <u32 as Decode<'_, Groto, Element>>::null,
        <u32 as Decode<'_, Groto, Element>>::decode,
        put,
      );
      let mut r = Reader::new(&[1, 0, 0, 0]);
      Elements::<Groto>::begin(&mut sink, Some(0), 0, &mut cx).unwrap();
      assert_eq!(
        Elements::<Groto>::value(&mut sink, &mut r, &mut cx),
        wrong(0)
      );
    }

    #[test]
    fn packed_uncounted_finishes_with_header_room() {
      let context = Context::default();
      let mut cx = DecodeCx::<Groto>::new(&context);
      let mut items = Vec::new();
      let put = PackedPut {
        items: &mut items,
        limit: None,
      };
      let mut sink = Each::new(
        <u32 as Decode<'_, Groto, Element>>::null,
        <u32 as Decode<'_, Groto, Element>>::decode,
        put,
      );
      let mut r = Reader::new(&[7, 0, 0, 0, 8, 0, 0, 0, 9, 0, 0, 0]);
      Elements::<Groto>::begin(&mut sink, None, 0, &mut cx).unwrap();
      for _ in 0..3 {
        Elements::<Groto>::value(&mut sink, &mut r, &mut cx).unwrap();
      }
      let packed: packvec::Vec<u32, DefaultSize> = finish(items, false, 0, cx.budget()).unwrap();
      assert_eq!(packed.as_slice(), [7, 8, 9]);
    }
  }
}
