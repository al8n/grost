//! The codecs of the view of numbers.
//!
//! They are generic over the marker of the element, because the view knows only at run time how its
//! numbers stand. Where they stand as the marker asks, the bytes are copied: strict decoding has made
//! sure that no others mean the same. Otherwise each number is written anew.

use super::{
  Groto, Out, Reader, Record,
  flavor::{Packed, header, size_items, varint_len, write_items},
};
use crate::{
  alloc::Allocator,
  codec::{
    Decode, Each, EachRef, Encode, Grow, PartialDecode, PartialEncode, Put, ReadList, Whole,
  },
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, Edited, EncodeError},
  limits::Budget,
  marker::{ListMarker, Marker, SetMarker, Wire},
  numbers::{Layout, Number, NumberItem, Numbers},
  shape::{IntoOwnedList, Keep},
};

/// How the values of a packed list stand when the marker of its element is `M`.
#[inline]
const fn layout<M: Wire<Groto>>() -> Layout {
  match M::FIXED {
    Some(_) => Layout::Fixed,
    None => Layout::Varint { zigzag: M::ZIGZAG },
  }
}

const OTHER_WIDTH: &str = "the raw value of this number has another width than its encoding";

/// Whether the raw values of `E` are as wide as the elements of `M`. A view that is read or written
/// with others is a mistake in an impl, and does not compile.
const fn same_width<M: Wire<Groto>, E: NumberItem>() -> bool {
  match M::FIXED {
    Some(width) => width == <Numbers<'_, E>>::WIDTH,
    None => true,
  }
}

/// The bitmap and the values, if the view holds them as `M` writes them.
#[inline]
fn held<'n, M: Wire<Groto>, E: NumberItem, A: Allocator>(
  list: &Numbers<'n, E, A>,
) -> Option<(Option<&'n [u8]>, &'n [u8])> {
  const { assert!(same_width::<M, E>(), "{}", OTHER_WIDTH) }
  let (stands, validity, values) = list.as_packed()?;
  (stands == layout::<M>()).then_some((validity, values))
}

/// How many bytes the packed list of these numbers takes.
fn size<M, E, A>(list: &Numbers<'_, E, A>, cx: &mut SizeCx<'_, Groto>) -> usize
where
  M: Wire<Groto>,
  E: Encode<Groto, M> + NumberItem,
  A: Allocator,
{
  let Some((validity, values)) = held::<M, E, A>(list) else {
    return size_items::<M, E, _, _>(list.iter(), &Whole, cx);
  };
  cx.delimited(|_| {
    let header = header(list.len() as u64, M::NULLABLE, validity.is_some());
    varint_len(header) + validity.map_or(0, <[u8]>::len) + values.len()
  })
}

/// Writes that list.
fn write<M, E, A>(
  list: &Numbers<'_, E, A>,
  out: &mut Out<'_>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  M: Wire<Groto>,
  E: Encode<Groto, M> + NumberItem,
  A: Allocator,
{
  let Some((validity, values)) = held::<M, E, A>(list) else {
    return write_items::<M, E, _, _>(list.iter(), &Whole, out, cx);
  };
  cx.delimited(out, |out, _| {
    out.varint64(header(list.len() as u64, M::NULLABLE, validity.is_some()))?;
    if let Some(bits) = validity {
      out.put(bits)?;
    }
    out.put(values)
  })
}

/// The codecs of the view under `$marker`: a list, or a set, which has the same bytes. A number has
/// no parts, so each partial codec is the whole one.
///
/// A view of a set keeps what comes twice. To look for it would need memory.
macro_rules! packed_view {
  ($($marker:ident),*) => {$(
    impl<M, E, A> Encode<Groto, $marker<M>> for Numbers<'_, E, A>
    where
      M: Wire<Groto>,
      E: Encode<Groto, M> + NumberItem,
      A: Allocator,
    {
      fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
        size::<M, E, A>(self, cx)
      }

      fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
        write::<M, E, A>(self, out, cx)
      }
    }

    impl<M, E, A> PartialEncode<Groto, $marker<M>> for Numbers<'_, E, A>
    where
      M: Wire<Groto>,
      E: Encode<Groto, M> + NumberItem,
      A: Allocator,
    {
      fn partial_encoded_len(
        &self,
        _: &<$marker<M> as Marker>::Selector,
        cx: &mut SizeCx<'_, Groto>,
      ) -> usize {
        size::<M, E, A>(self, cx)
      }

      fn partial_encode(
        &self,
        _: &<$marker<M> as Marker>::Selector,
        out: &mut Out<'_>,
        cx: &mut WriteCx<'_, Groto>,
      ) -> Result<(), EncodeError> {
        write::<M, E, A>(self, out, cx)
      }
    }

    impl<'de: 'a, 'a, M, E, A> Decode<'de, Groto, $marker<M>, A> for Numbers<'a, E, A>
    where
      M: Wire<Groto>,
      E: Decode<'de, Groto, M, A> + NumberItem,
      A: Allocator + Clone,
    {
      fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>) -> Result<Self, DecodeError> {
        check::<M, E, A>(r, E::null, E::decode, cx).map(view::<M, E, A>)
      }

      fn merge(
        self,
        r: &mut Reader<'de>,
        cx: &mut DecodeCx<'_, Groto, A>,
      ) -> Result<Self, DecodeError> {
        let at = r.offset();
        let more = <Self as Decode<'de, Groto, $marker<M>, A>>::decode(r, cx)?;
        joined(self, more, at, cx)
      }
    }

    impl<'de: 'a, 'a, M, E, A> PartialDecode<'de, Groto, $marker<M>, A> for Numbers<'a, E, A>
    where
      M: Wire<Groto>,
      E: Decode<'de, Groto, M, A> + NumberItem,
      A: Allocator + Clone,
    {
      fn partial_decode(
        r: &mut Reader<'de>,
        _: &<$marker<M> as Marker>::Selector,
        cx: &mut DecodeCx<'_, Groto, A>,
      ) -> Result<Self, DecodeError> {
        check::<M, E, A>(r, E::null, E::decode, cx).map(view::<M, E, A>)
      }

      fn partial_merge(
        self,
        r: &mut Reader<'de>,
        _: &<$marker<M> as Marker>::Selector,
        cx: &mut DecodeCx<'_, Groto, A>,
      ) -> Result<Self, DecodeError> {
        <Self as Decode<'de, Groto, $marker<M>, A>>::merge(self, r, cx)
      }
    }
  )*};
}
packed_view!(ListMarker, SetMarker);

impl<E: NumberItem, A: Allocator> EachRef<E> for Numbers<'_, E, A> {
  #[inline]
  fn each<X>(&self, mut f: impl FnMut(&E) -> Result<(), X>) -> Result<(), X> {
    self.iter().try_for_each(|item| f(&item))
  }
}

/// The numbers of both, in a vector.
#[cfg(any(feature = "std", feature = "alloc"))]
fn joined<'a, E: NumberItem, A: Allocator + Clone>(
  mut list: Numbers<'a, E, A>,
  more: Numbers<'a, E, A>,
  at: usize,
  cx: &mut DecodeCx<'_, Groto, A>,
) -> Result<Numbers<'a, E, A>, DecodeError> {
  list.add(more.iter(), cx.budget(), at)?;
  Ok(list)
}

/// Without a heap there is nowhere to add them up.
#[cfg(not(any(feature = "std", feature = "alloc")))]
fn joined<'a, E, A: Allocator>(
  _: Numbers<'a, E, A>,
  _: Numbers<'a, E, A>,
  at: usize,
  _: &mut DecodeCx<'_, Groto, A>,
) -> Result<Numbers<'a, E, A>, DecodeError> {
  Err(DecodeError::new(DecodeErrorKind::MixedDelivery, at))
}

/// A list whose elements came in records of their own is collected.
#[cfg(any(feature = "std", feature = "alloc"))]
impl<'a, E: NumberItem, A: Allocator + Clone> Grow<'a, Groto, E, A> for Numbers<'a, E, A> {
  fn grow(
    container: &mut Option<Self>,
    item: E,
    at: usize,
    _: Record<'a>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<(), DecodeError> {
    let list =
      container.get_or_insert_with(|| Numbers::collected_in(cx.budget().allocator().clone()));
    list.add([item].into_iter(), cx.budget(), at)
  }

  fn join(
    self,
    more: Self,
    at: usize,
    _: Record<'a>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    joined(self, more, at, cx)
  }
}

/// Without a heap the view walks the records of the stream. There is nowhere to add them up with
/// those of a packed record. So that is [`MixedDelivery`](DecodeErrorKind::MixedDelivery) wherever a
/// policy would add them up, which is `ProtobufMerge`, and so is a second packed record.
#[cfg(not(any(feature = "std", feature = "alloc")))]
impl<'a, E: NumberItem, A: Allocator> Grow<'a, Groto, E, A> for Numbers<'a, E, A> {
  fn grow(
    container: &mut Option<Self>,
    _: E,
    at: usize,
    record: Record<'a>,
    _: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<(), DecodeError> {
    match container {
      Some(list) => {
        if list.lengthen(|stretch| record.since(stretch)) {
          Ok(())
        } else {
          Err(DecodeError::new(DecodeErrorKind::MixedDelivery, at))
        }
      }
      None => {
        let (stretch, element) = (record.stretch(), record.element());
        *container = Some(Numbers::scattered(stretch, element, record.zigzag()));
        Ok(())
      }
    }
  }

  fn join(
    self,
    more: Self,
    at: usize,
    _: Record<'a>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    joined(self, more, at, cx)
  }
}

impl<'a, M, E, A> ReadList<'a, Groto, M, E, A> for Numbers<'a, E, A>
where
  M: Wire<Groto>,
  E: NumberItem,
  A: Allocator,
{
  fn read(
    r: &mut Reader<'a>,
    null: impl Fn(usize, &mut DecodeCx<'_, Groto, A>) -> Result<Option<E>, DecodeError>,
    one: impl FnMut(&mut Reader<'a>, &mut DecodeCx<'_, Groto, A>) -> Result<E, DecodeError>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    check::<M, E, A>(r, null, one, cx).map(view::<M, E, A>)
  }
}

/// Checks a list of numbers, and gives back where they stand. Nothing is charged, because nothing is
/// allocated.
///
/// Each number is read once, by `one`. Where every pattern of a fixed width is a number there is
/// nothing to learn from that: the count fits the bytes. Then only the nulls are looked at.
fn check<'de, M: Wire<Groto>, E: NumberItem, A>(
  r: &mut Reader<'de>,
  null: impl Fn(usize, &mut DecodeCx<'_, Groto, A>) -> Result<Option<E>, DecodeError>,
  one: impl FnMut(&mut Reader<'de>, &mut DecodeCx<'_, Groto, A>) -> Result<E, DecodeError>,
  cx: &mut DecodeCx<'_, Groto, A>,
) -> Result<Packed<'de>, DecodeError> {
  const { assert!(same_width::<M, E>(), "{}", OTHER_WIDTH) }
  let list = Packed::open::<M>(r)?;
  if M::FIXED.is_some() && <E::Number as Number>::EVERY_PATTERN {
    list.each_null::<M>(|at| match null(at, cx)? {
      Some(_) => Ok(()),
      None => Err(DecodeError::new(DecodeErrorKind::UnexpectedNullElement, at)),
    })?;
    return Ok(list);
  }
  list
    .clone()
    .read::<M, _, _>(&mut Each::new(null, one, Nowhere), cx)?;
  Ok(list)
}

/// A view of numbers that [`check`] has read.
#[inline]
fn view<M: Wire<Groto>, E: NumberItem, A: Allocator>(list: Packed<'_>) -> Numbers<'_, E, A> {
  Numbers::packed(layout::<M>(), list.count, list.validity, list.values.rest())
}

/// Lets each element go.
struct Nowhere;

/// It makes no room, and pays nothing.
impl<E> Put<E> for Nowhere {
  #[inline]
  fn reserve<A>(&mut self, _: usize, _: usize, _: &mut Budget<A>) -> Result<(), DecodeError> {
    Ok(())
  }

  #[inline]
  fn room_for<A>(&mut self, _: &E, _: usize, _: &mut Budget<A>) -> Result<(), DecodeError> {
    Ok(())
  }

  #[inline]
  fn put(&mut self, _: E, _: usize) -> Result<(), DecodeError> {
    Ok(())
  }
}

/// `A` is the allocator of what the view may hold, and `B` that of the copy.
impl<E: NumberItem, A: Allocator, B> IntoOwnedList<Groto, E, B> for Numbers<'_, E, A> {
  fn len(&self) -> usize {
    Numbers::len(self)
  }

  fn each_owned(
    &self,
    _: &mut DecodeCx<'_, Groto, B>,
    push: impl FnMut(E) -> Result<(), DecodeError>,
  ) -> Result<(), DecodeError> {
    self.iter().try_for_each(push)
  }
}

impl<E, A: Allocator> Keep<()> for Numbers<'_, E, A> {
  #[inline]
  fn keep(&mut self, _: &()) -> Result<(), Edited> {
    Ok(())
  }
}

#[cfg(test)]
mod of_a_stream;
#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
