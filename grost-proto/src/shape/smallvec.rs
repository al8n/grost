//! Inline-with-spill vectors (`smallvec::SmallVec<[T; N]>`), behind feature `smallvec_1`.
//!
//! `SmallVec` takes its heap memory from [`Global`](crate::alloc::Global) alone when it spills
//! past `N`, so it is read under [`Global`](crate::alloc::Global) alone. Elements that fit inline
//! (`len <= N`) take nothing from the memory budget and make no heap allocation.

use smallvec_1::SmallVec;

use crate::{
  codec::{Encode, PartialEncode},
  context::{SizeCx, WriteCx},
  error::{Edited, EncodeError},
  groto::{Groto, Out},
  marker::BytesMarker,
  shape::{Keep, OwnedShape, list::list},
};

list!([, const N: usize] SmallVec<[T; N]>);

impl<T: OwnedShape, const N: usize> OwnedShape for SmallVec<[T; N]> {
  type Partial = SmallVec<[T::Partial; N]>;
  type PartialValue = SmallVec<[T::Partial; N]>;
}

impl<S, R: Keep<S>, const N: usize> Keep<S> for SmallVec<[R; N]> {
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    self.iter_mut().try_for_each(|item| item.keep(sel))
  }
}

impl<const N: usize> Encode<Groto, BytesMarker> for SmallVec<[u8; N]> {
  #[inline]
  fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    <[u8] as Encode<Groto, BytesMarker>>::encoded_len(self, cx)
  }

  #[inline]
  fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    <[u8] as Encode<Groto, BytesMarker>>::encode(self, out, cx)
  }
}

impl<const N: usize> PartialEncode<Groto, BytesMarker> for SmallVec<[u8; N]> {
  #[inline]
  fn partial_encoded_len(&self, _: &(), cx: &mut SizeCx<'_, Groto>) -> usize {
    <[u8] as Encode<Groto, BytesMarker>>::encoded_len(self, cx)
  }

  #[inline]
  fn partial_encode(
    &self,
    _: &(),
    out: &mut Out<'_>,
    cx: &mut WriteCx<'_, Groto>,
  ) -> Result<(), EncodeError> {
    <[u8] as Encode<Groto, BytesMarker>>::encode(self, out, cx)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  use smallvec_1::SmallVec;

  use crate::{
    alloc::Global,
    codec::{Decode, Each, Grow, PartialDecode, Put},
    context::DecodeCx,
    error::{CompleteError, DecodeError, DecodeErrorKind},
    flavor::Flavor,
    groto::{Groto, Reader},
    limits::Budget,
    marker::{BytesMarker, ListMarker, Wire},
    shape::{Complete, IntoOwnedList, IntoOwnedShape, list::list_shape},
  };

  /// Pushes an element for which room already exists; refuses a full buffer rather than letting
  /// `SmallVec::push` allocate unchecked.
  #[inline]
  fn push_small<T, const N: usize>(
    list: &mut SmallVec<[T; N]>,
    item: T,
    at: usize,
  ) -> Result<(), DecodeError> {
    if list.len() == list.capacity() {
      return Err(DecodeError::new(DecodeErrorKind::LengthMismatch, at));
    }
    list.push(item);
    Ok(())
  }

  /// Makes room for `n` more elements in `list`, charging only the heap capacity growth beyond
  /// `paid` already-charged elements.
  fn make_room_beside<T, B, const N: usize>(
    list: &mut SmallVec<[T; N]>,
    n: usize,
    paid: usize,
    at: usize,
    budget: &mut Budget<B>,
  ) -> Result<(), DecodeError> {
    let free = list.capacity() - list.len();
    if n <= free {
      return Ok(());
    }
    let needed = list
      .len()
      .checked_add(n)
      .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
    let old_heap = if list.spilled() { list.capacity() } else { 0 };
    let size = size_of::<T>();
    let first = if size <= 1_024 { 4 } else { 1 };
    let left = budget.remaining_memory().checked_div(size);
    let max_new_heap = left.map_or(usize::MAX, |left| {
      old_heap.saturating_add(paid).saturating_add(left)
    });
    let doubled = list.capacity().saturating_mul(2).max(first).max(needed);
    let target = doubled.min(max_new_heap).max(needed);
    let charge = target.saturating_sub(old_heap).saturating_sub(paid);
    budget.charge_elements(charge, size, at)?;
    list
      .try_reserve_exact(target - list.len())
      .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))
  }

  /// Concatenates `more` onto `list`. Both halves have already paid for their heap capacity.
  fn add_small<T, B, const N: usize>(
    mut list: SmallVec<[T; N]>,
    more: SmallVec<[T; N]>,
    at: usize,
    budget: &mut Budget<B>,
  ) -> Result<SmallVec<[T; N]>, DecodeError> {
    if more.is_empty() {
      return Ok(list);
    }
    if list.is_empty() {
      return Ok(more);
    }
    let paid = if more.spilled() { more.capacity() } else { 0 };
    make_room_beside(&mut list, more.len(), paid, at, budget)?;
    list.extend(more);
    Ok(list)
  }

  fn map_smallvec<T, U, const N: usize>(
    list: SmallVec<[T; N]>,
    budget: &mut Budget,
    mut f: impl FnMut(T, &mut Budget) -> Result<U, CompleteError>,
  ) -> Result<SmallVec<[U; N]>, CompleteError> {
    let count = list.len();
    let old = if list.spilled() {
      count.saturating_mul(size_of::<T>())
    } else {
      0
    };
    let new = if count > N {
      count
        .checked_mul(size_of::<U>())
        .ok_or(CompleteError::MemoryLimit)?
    } else {
      0
    };
    budget.charge_growth_of(old, new)?;
    let mut mapped = SmallVec::new();
    if count > N {
      mapped
        .try_reserve_exact(count)
        .map_err(|_| CompleteError::OutOfMemory)?;
    }
    for item in list {
      mapped.push(f(item, budget)?);
    }
    Ok(mapped)
  }

  impl<T: Complete, const N: usize> Complete for SmallVec<[T; N]> {
    fn into_partial(self, budget: &mut Budget) -> Result<Self::Partial, CompleteError> {
      map_smallvec(self, budget, T::into_partial)
    }

    fn into_partial_value(
      self,
      budget: &mut Budget,
    ) -> Result<Option<Self::PartialValue>, CompleteError> {
      map_smallvec(self, budget, T::into_partial).map(Some)
    }

    fn complete(partial: Self::Partial, budget: &mut Budget) -> Result<Self, CompleteError> {
      map_smallvec(partial, budget, T::complete)
    }

    fn complete_value(
      partial: Self::PartialValue,
      budget: &mut Budget,
    ) -> Result<Self, CompleteError> {
      map_smallvec(partial, budget, T::complete)
    }
  }

  impl<T, const N: usize> Put<T> for &mut SmallVec<[T; N]> {
    #[inline]
    fn reserve<B>(
      &mut self,
      n: usize,
      at: usize,
      budget: &mut Budget<B>,
    ) -> Result<(), DecodeError> {
      if n <= self.capacity() - self.len() {
        return Ok(());
      }
      let old_heap = if self.spilled() { self.capacity() } else { 0 };
      let target = self
        .len()
        .checked_add(n)
        .ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
      budget.charge_elements(target.saturating_sub(old_heap), size_of::<T>(), at)?;
      self
        .try_reserve_exact(n)
        .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))
    }

    #[inline]
    fn room_for<B>(&mut self, _: &T, at: usize, budget: &mut Budget<B>) -> Result<(), DecodeError> {
      make_room_beside(self, 1, 0, at, budget)
    }

    #[inline]
    fn put(&mut self, item: T, at: usize) -> Result<(), DecodeError> {
      push_small(self, item, at)
    }
  }

  impl<'de, F, M, T, const N: usize> Decode<'de, F, ListMarker<M>> for SmallVec<[T; N]>
  where
    F: Flavor,
    M: Wire<F>,
    T: Decode<'de, F, M>,
  {
    fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
      let mut items = Self::new();
      F::read_list::<M, _, _>(r, &mut Each::new(T::null, T::decode, &mut items), cx)?;
      Ok(items)
    }

    fn merge(self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let more = <Self as Decode<'de, F, ListMarker<M>>>::decode(r, cx)?;
      add_small(self, more, at, cx.budget())
    }
  }

  impl<'de, F, M, T, const N: usize> PartialDecode<'de, F, ListMarker<M>> for SmallVec<[T; N]>
  where
    F: Flavor,
    M: Wire<F>,
    T: PartialDecode<'de, F, M>,
  {
    fn partial_decode(
      r: &mut F::Reader<'de>,
      sel: &M::Selector,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self, DecodeError> {
      let mut items = Self::new();
      let one = |r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>| T::partial_decode(r, sel, cx);
      F::read_list::<M, _, _>(r, &mut Each::new(T::null, one, &mut items), cx)?;
      Ok(items)
    }

    fn partial_merge(
      self,
      r: &mut F::Reader<'de>,
      sel: &M::Selector,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self, DecodeError> {
      let at = F::offset(r);
      let more = <Self as PartialDecode<'de, F, ListMarker<M>>>::partial_decode(r, sel, cx)?;
      add_small(self, more, at, cx.budget())
    }
  }

  impl<'a, F: Flavor, T, const N: usize> Grow<'a, F, T> for SmallVec<[T; N]> {
    fn grow(
      container: &mut Option<Self>,
      item: T,
      at: usize,
      _: F::Record<'a>,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<(), DecodeError> {
      let list = container.get_or_insert_with(Self::new);
      make_room_beside(list, 1, 0, at, cx.budget())?;
      push_small(list, item, at)
    }

    fn join(
      self,
      more: Self,
      at: usize,
      _: F::Record<'a>,
      cx: &mut DecodeCx<'_, F>,
    ) -> Result<Self, DecodeError> {
      add_small(self, more, at, cx.budget())
    }
  }

  impl<F, T, L, const N: usize> IntoOwnedShape<F, SmallVec<[T; N]>> for L
  where
    F: Flavor,
    L: IntoOwnedList<F, T>,
  {
    fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<SmallVec<[T; N]>, DecodeError> {
      let count = <L as IntoOwnedList<F, T>>::len(self);
      let mut items = SmallVec::new();
      if count > items.capacity() {
        cx.charge_copy(count, size_of::<T>())?;
        items
          .try_reserve_exact(count)
          .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, 0))?;
      }
      <L as IntoOwnedList<F, T>>::each_owned(self, cx, |item| push_small(&mut items, item, 0))?;
      Ok(items)
    }
  }

  impl<'de, const N: usize> Decode<'de, Groto, BytesMarker> for SmallVec<[u8; N]> {
    fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
      let at = r.offset();
      let bytes = <&'de [u8] as Decode<'de, Groto, BytesMarker>>::decode(r, cx)?;
      let mut out = Self::new();
      if bytes.len() > out.capacity() {
        cx.budget().charge_elements(bytes.len(), 1, at)?;
        out
          .try_reserve_exact(bytes.len())
          .map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))?;
      }
      out.extend_from_slice(bytes);
      Ok(out)
    }
  }

  impl<'de, const N: usize> PartialDecode<'de, Groto, BytesMarker> for SmallVec<[u8; N]> {
    #[inline]
    fn partial_decode(
      r: &mut Reader<'de>,
      _: &(),
      cx: &mut DecodeCx<'_, Groto>,
    ) -> Result<Self, DecodeError> {
      <Self as Decode<'de, Groto, BytesMarker>>::decode(r, cx)
    }
  }

  list_shape!([, const N: usize] SmallVec<[T; N]>, Global, []);
}
