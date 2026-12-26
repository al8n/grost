//! packvec's handles: what a text and a string of bytes are in a message, unless its type chooses others.
//!
//! A short value stands in the handle itself, and a longer one in one block of the handle's
//! allocator. Each of the four is written over every allocator, and read under its own.

use packvec::{InlineSize, Utf8Vec, Utf8VecMut};

use crate::{
  alloc::Allocator,
  codec::{Encode, PartialEncode},
  context::{SizeCx, WriteCx},
  error::{CompleteError, Edited, EncodeError},
  groto::{Groto, Out, WireType},
  limits::Budget,
  marker::{BytesMarker, StringMarker},
  shape::{Complete, Encodable, Keep, Never, OwnedShape, Selectable},
};

/// What a handle is under every flavor: a leaf. `packvec::Vec<T, S, A>` has these for every leaf
/// element `T` in `shape::packed`.
macro_rules! leaf_shapes {
  ($($ty:ty;)*) => {$(
    impl<S: InlineSize, A: Allocator> Selectable for $ty {
      type Selector = ();
      type Null = Never;
    }

    /// It is there or it is not, so its partial shapes are itself.
    impl<S: InlineSize, A: Allocator> OwnedShape for $ty {
      type Partial = Self;
      type PartialValue = Self;
    }

    /// It takes no memory, so it is the same in every build. `A` is the allocator of the handle itself.
    impl<S: InlineSize, A: Allocator> Complete<A> for $ty {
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

    impl<S: InlineSize, A: Allocator> Keep<()> for $ty {
      #[inline]
      fn keep(&mut self, _: &()) -> Result<(), Edited> {
        Ok(())
      }
    }
  )*};
}
leaf_shapes! {
  Utf8Vec<S, A>;
  Utf8VecMut<S, A>;
  packvec::VecMut<u8, S, A>;
}

/// How groto writes a handle: as the `$lent` that it holds.
macro_rules! written {
  ($($ty:ty: $lent:ty, $marker:ty;)*) => {$(
    impl<S: InlineSize, A: Allocator> Encode<Groto, $marker> for $ty {
      #[inline]
      fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
        <$lent as Encode<Groto, $marker>>::encoded_len(self, cx)
      }

      #[inline]
      fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
        <$lent as Encode<Groto, $marker>>::encode(self, out, cx)
      }
    }

    impl<S: InlineSize, A: Allocator> PartialEncode<Groto, $marker> for $ty {
      #[inline]
      fn partial_encoded_len(&self, _: &(), cx: &mut SizeCx<'_, Groto>) -> usize {
        <$lent as Encode<Groto, $marker>>::encoded_len(self, cx)
      }

      #[inline]
      fn partial_encode(
        &self,
        _: &(),
        out: &mut Out<'_>,
        cx: &mut WriteCx<'_, Groto>,
      ) -> Result<(), EncodeError> {
        <$lent as Encode<Groto, $marker>>::encode(self, out, cx)
      }
    }

    impl<S: InlineSize, A: Allocator> Encodable<Groto> for $ty {
      type Value = $marker;
      type Single = $marker;
      type Element = $marker;
      const STREAM_ELEMENT: Option<WireType> = None;
    }
  )*};
}
written! {
  Utf8Vec<S, A>: str, StringMarker;
  Utf8VecMut<S, A>: str, StringMarker;
  packvec::Vec<u8, S, A>: [u8], BytesMarker;
  packvec::VecMut<u8, S, A>: [u8], BytesMarker;
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  use packvec::{TryReserveError, WritableSize};

  use super::*;
  use crate::{
    codec::{Decode, PartialDecode},
    context::DecodeCx,
    error::{DecodeError, DecodeErrorKind, Rejected},
    groto::Reader,
    shape::{
      IntoOwnedShape, Shape,
      list::{one_form, vec_lists},
    },
  };

  /// What a block beside the bytes of a handle costs: the header itself, plus any alignment padding
  /// added when the header lives in the tail of the byte allocation.
  trait HandleBlock {
    /// Bytes reserved beside `len` payload bytes once a handle spills to the heap, or `None` if
    /// that overhead does not fit a `usize`.
    const OVERHEAD: Option<usize>;
  }

  /// Word type of the reference count inside `packvec`'s shared header.
  #[cfg(target_has_atomic = "ptr")]
  type Strong = core::sync::atomic::AtomicUsize;

  /// Word type of the reference count when pointer-width atomics are absent.
  #[cfg(not(target_has_atomic = "ptr"))]
  type Strong = usize;

  /// Beside the bytes of an immutable handle: what its clones share.
  ///
  /// Mirrors `packvec`'s `#[repr(C)]` shared-vector header (four machine words followed by `A`).
  /// Unlike `limits::header_and_items` (header before bytes), `packvec` places this header at the
  /// tail of the byte buffer and reserves up to `align_of::<Self>() - 1` extra bytes for tail
  /// alignment padding.
  #[repr(C)]
  struct Shared<A> {
    _strong: Strong,
    _base: *const u8,
    _len: usize,
    _capacity: usize,
    _alloc: A,
  }

  impl<A> HandleBlock for Shared<A> {
    const OVERHEAD: Option<usize> = size_of::<Self>().checked_add(align_of::<Self>() - 1);
  }

  /// Beside the bytes of a mutable handle: where its window on them stands.
  ///
  /// Unlike `limits::header_and_items`, `packvec` allocates the window block and byte buffer as two
  /// separate allocations, so no inter-field padding is added between them.
  struct Window<A> {
    _words: [usize; 6],
    _alloc: A,
  }

  impl<A> HandleBlock for Window<A> {
    const OVERHEAD: Option<usize> = Some(size_of::<Self>());
  }

  /// The most that a copy of `len` bytes takes from an allocator, by a handle that holds up to
  /// `inline` of them itself: the bytes, and a `Block` beside them. Returns `None` if the total
  /// overflows `usize`. `packvec` promises no number, so a test compares this one with what an
  /// allocator is asked for.
  const fn taken<Block: HandleBlock>(len: usize, inline: usize) -> Option<usize> {
    if len <= inline {
      Some(0)
    } else if let Some(overhead) = Block::OVERHEAD {
      len.checked_add(overhead)
    } else {
      None
    }
  }

  /// Charges `budget` for copying `len` bytes into a handle with inline capacity `inline` and heap
  /// overhead described by `Block`.
  #[inline]
  fn charge_handle<Block: HandleBlock, A>(
    budget: &mut Budget<A>,
    len: usize,
    inline: usize,
    at: usize,
  ) -> Result<(), DecodeError> {
    let taken =
      taken::<Block>(len, inline).ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, at))?;
    budget.charge_elements(taken, 1, at)
  }

  /// Why a handle took no copy of what stands at `at`.
  #[cold]
  fn refused(error: TryReserveError, at: usize) -> DecodeError {
    let kind = match error {
      TryReserveError::Bounded(_) => {
        DecodeErrorKind::Rejected(Rejected::new("longer than its type holds"))
      }
      TryReserveError::CapacityOverflow | TryReserveError::AllocError => {
        DecodeErrorKind::OutOfMemory
      }
    };
    DecodeError::new(kind, at)
  }

  /// How a handle of the budget `S` is read: from any input, and as a copy, in memory of its own
  /// allocator. It borrows as a `$lent`, and keeps a `$block` beside bytes that do not stand in it.
  macro_rules! read {
    ($($ty:ty, [$($size:tt)*]: $lent:ty, $marker:ty, $copy:ident, $block:ident;)*) => {$(
      impl<'de, S: $($size)*, A: Allocator + Clone> Decode<'de, Groto, $marker, A> for $ty {
        fn decode(
          r: &mut Reader<'de>,
          cx: &mut DecodeCx<'_, Groto, A>,
        ) -> Result<Self, DecodeError> {
          let at = r.offset();
          let lent = <&'de $lent as Decode<'de, Groto, $marker, A>>::decode(r, cx)?;
          let budget = cx.budget();
          charge_handle::<$block<A>, _>(
            budget,
            lent.len(),
            packvec::Vec::<u8, S>::INLINE_CAPACITY,
            at,
          )?;
          <$ty>::$copy(lent, budget.allocator().clone()).map_err(|error| refused(error, at))
        }
      }

      impl<'de, S: $($size)*, A: Allocator + Clone> PartialDecode<'de, Groto, $marker, A> for $ty {
        #[inline]
        fn partial_decode(
          r: &mut Reader<'de>,
          _: &(),
          cx: &mut DecodeCx<'_, Groto, A>,
        ) -> Result<Self, DecodeError> {
          <Self as Decode<'de, Groto, $marker, A>>::decode(r, cx)
        }
      }

      impl<S: $($size)*, A: Allocator + Clone> IntoOwnedShape<Groto, $ty, A> for &$lent {
        fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto, A>) -> Result<$ty, DecodeError> {
          let budget = cx.budget();
          charge_handle::<$block<A>, _>(
            budget,
            self.len(),
            packvec::Vec::<u8, S>::INLINE_CAPACITY,
            0,
          )?;
          <$ty>::$copy(self, budget.allocator().clone()).map_err(|error| refused(error, 0))
        }
      }

      impl<S: $($size)*, A: Allocator + Clone> Shape<Groto, A> for $ty {
        type Ref<'a>
          = &'a $lent
        where
          Self: 'a;
        type PartialRef<'a>
          = &'a $lent
        where
          Self: 'a;
        type PartialRefValue<'a>
          = &'a $lent
        where
          Self: 'a;
        vec_lists!(A);
        one_form!(Groto, A);

        #[inline]
        fn decode_ref<'a>(
          r: &mut Reader<'a>,
          cx: &mut DecodeCx<'_, Groto, A>,
        ) -> Result<&'a $lent, DecodeError>
        where
          Self: 'a,
        {
          <&'a $lent as Decode<'a, Groto, $marker, A>>::decode(r, cx)
        }

        #[inline]
        fn decode_partial_ref<'a>(
          r: &mut Reader<'a>,
          _: &(),
          cx: &mut DecodeCx<'_, Groto, A>,
        ) -> Result<&'a $lent, DecodeError>
        where
          Self: 'a,
        {
          <&'a $lent as Decode<'a, Groto, $marker, A>>::decode(r, cx)
        }
      }
    )*};
  }
  read! {
    Utf8Vec<S, A>, [InlineSize]: str, StringMarker, try_copy_from_str_in, Shared;
    Utf8VecMut<S, A>, [WritableSize<u8>]: str, StringMarker, try_copy_from_str_in, Window;
    packvec::Vec<u8, S, A>, [InlineSize]: [u8], BytesMarker, try_copy_from_slice_in, Shared;
    packvec::VecMut<u8, S, A>, [WritableSize<u8>]: [u8], BytesMarker, try_copy_from_slice_in, Window;
  }

  #[cfg(test)]
  mod tests {
    use super::*;
    use crate::{alloc::Global, limits::Limits};

    #[repr(align(64))]
    struct Aligned64 {
      _bytes: [u8; 64],
    }

    #[repr(align(64))]
    struct Aligned64Zst;

    #[test]
    fn shared_charge_includes_repr_c_header_and_alignment_padding() {
      let expected_64 = 32 + size_of::<Shared<Aligned64>>() + (align_of::<Shared<Aligned64>>() - 1);
      assert_eq!(taken::<Shared<Aligned64>>(32, 0), Some(expected_64));
      assert_eq!(taken::<Shared<Aligned64>>(32, 32), Some(0));

      let expected_zst =
        32 + size_of::<Shared<Aligned64Zst>>() + (align_of::<Shared<Aligned64Zst>>() - 1);
      assert_eq!(taken::<Shared<Aligned64Zst>>(32, 0), Some(expected_zst));

      let expected_global = 32 + size_of::<Shared<Global>>() + (align_of::<Shared<Global>>() - 1);
      assert_eq!(taken::<Shared<Global>>(32, 0), Some(expected_global));

      #[cfg(target_pointer_width = "64")]
      {
        // Four 8-byte words + 32-byte gap + 64-byte allocator = 128-byte header;
        // plus 63 bytes worst-case tail alignment padding = 191 overhead -> 223 total.
        assert_eq!(size_of::<Shared<Aligned64>>(), 128);
        assert_eq!(align_of::<Shared<Aligned64>>(), 64);
        assert_eq!(taken::<Shared<Aligned64>>(32, 0), Some(223));

        // Four 8-byte words + 32-byte tail pad = 64-byte header + 63 padding = 127 -> 159 total.
        assert_eq!(size_of::<Shared<Aligned64Zst>>(), 64);
        assert_eq!(taken::<Shared<Aligned64Zst>>(32, 0), Some(159));

        // Four 8-byte words (32B, align 8) + 7 padding = 39 -> 71 total.
        assert_eq!(size_of::<Shared<Global>>(), 32);
        assert_eq!(taken::<Shared<Global>>(32, 0), Some(71));
      }
    }

    #[test]
    fn handle_charge_refuses_overflow_and_short_budget() {
      assert_eq!(taken::<Shared<Aligned64>>(usize::MAX, 0), None);
      assert_eq!(taken::<Window<Aligned64>>(usize::MAX, 0), None);

      let mut unlimited = Budget::new(Limits::DEFAULT.with_element_memory(usize::MAX));
      assert_eq!(
        charge_handle::<Shared<Aligned64>, _>(&mut unlimited, usize::MAX, 0, 7),
        Err(DecodeError::new(DecodeErrorKind::MemoryLimit, 7))
      );

      let full = taken::<Shared<Aligned64>>(32, 0).expect("fits usize");
      let mut short = Budget::new(Limits::DEFAULT.with_element_memory(full - 1));
      assert_eq!(
        charge_handle::<Shared<Aligned64>, _>(&mut short, 32, 0, 5),
        Err(DecodeError::new(DecodeErrorKind::MemoryLimit, 5))
      );

      let mut exact = Budget::new(Limits::DEFAULT.with_element_memory(full));
      assert_eq!(
        charge_handle::<Shared<Aligned64>, _>(&mut exact, 32, 0, 5),
        Ok(())
      );
    }
  }
}
