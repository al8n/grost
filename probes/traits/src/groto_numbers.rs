//! The codecs of the view of numbers. They are generic over the marker of the element, because the
//! view knows only at run time how its numbers stand.
use crate::{grost::*, groto::*};
use numbers::{Layout, NumberItem, Numbers};

/// How the values of a packed list stand when the marker of its element is `M`.
fn layout<M: Wire<Groto>>() -> Layout {
  match M::FIXED {
    Some(_) => Layout::Fixed,
    None => Layout::Varint { zigzag: M::ZIGZAG },
  }
}
/// The bitmap and the values, if the view holds them as `M` writes them.
fn held<'n, M: Wire<Groto>, E: NumberItem + Clone>(
  list: &Numbers<'n, E>,
) -> Option<(Option<&'n [u8]>, &'n [u8])> {
  let (held, validity, values) = list.as_packed()?;
  (held == layout::<M>()).then_some((validity, values))
}
/// The count, with the null bit where a null may stand, and the bitmap.
fn head(nullable: bool, count: usize, validity: Option<&[u8]>) -> Vec<u8> {
  let mut h = Vec::new();
  put_varint(
    &mut h,
    if nullable {
      (count as u64) << 1 | u64::from(validity.is_some())
    } else {
      count as u64
    },
  );
  h.extend_from_slice(validity.unwrap_or(&[]));
  h
}

impl<M, E> Encode<Groto, ListMarker<M>> for Numbers<'_, E>
where
  M: Wire<Groto>,
  E: Encode<Groto, M> + NumberItem + Clone,
{
  fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    match held::<M, E>(self) {
      Some((validity, values)) => {
        let n = head(M::NULLABLE, self.len(), validity).len() + values.len();
        varint_len(n as u64) + n
      }
      // A product would size and write each element as it walks. This one collects.
      None => <Vec<E> as Encode<Groto, ListMarker<M>>>::encoded_len(&self.iter().collect(), cx),
    }
  }
  fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    let Some((validity, values)) = held::<M, E>(self) else {
      return <Vec<E> as Encode<Groto, ListMarker<M>>>::encode(&self.iter().collect(), out, cx);
    };
    let head = head(M::NULLABLE, self.len(), validity);
    put_varint(out.buf, (head.len() + values.len()) as u64);
    out.buf.extend_from_slice(&head);
    out.buf.extend_from_slice(values); // strict decoding made these bytes canonical
    Ok(())
  }
}
impl<M, E> PartialEncode<Groto, ListMarker<M>> for Numbers<'_, E>
where
  M: Wire<Groto>,
  E: Encode<Groto, M> + NumberItem + Clone,
{
  fn partial_encoded_len(&self, _: &M::Selector, cx: &mut SizeCx<'_, Groto>) -> usize {
    <Self as Encode<Groto, ListMarker<M>>>::encoded_len(self, cx)
  }
  fn partial_encode(
    &self,
    _: &M::Selector,
    out: &mut Out<'_>,
    cx: &mut WriteCx<'_, Groto>,
  ) -> Result<(), EncodeError> {
    <Self as Encode<Groto, ListMarker<M>>>::encode(self, out, cx)
  }
}
impl<M, E> Forward<Groto, ListMarker<M>> for Numbers<'_, E>
where
  M: Wire<Groto>,
  E: Encode<Groto, M> + NumberItem + Clone,
{
}
// A set has the bytes of a list.
impl<M, E> Encode<Groto, SetMarker<M>> for Numbers<'_, E>
where
  M: Wire<Groto>,
  E: Encode<Groto, M> + NumberItem + Clone,
{
  fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    <Self as Encode<Groto, ListMarker<M>>>::encoded_len(self, cx)
  }
  fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    <Self as Encode<Groto, ListMarker<M>>>::encode(self, out, cx)
  }
}
impl<M, E> PartialEncode<Groto, SetMarker<M>> for Numbers<'_, E>
where
  M: Wire<Groto>,
  E: Encode<Groto, M> + NumberItem + Clone,
{
  fn partial_encoded_len(&self, _: &bool, cx: &mut SizeCx<'_, Groto>) -> usize {
    <Self as Encode<Groto, ListMarker<M>>>::encoded_len(self, cx)
  }
  fn partial_encode(
    &self,
    _: &bool,
    out: &mut Out<'_>,
    cx: &mut WriteCx<'_, Groto>,
  ) -> Result<(), EncodeError> {
    <Self as Encode<Groto, ListMarker<M>>>::encode(self, out, cx)
  }
}
impl<M, E> Forward<Groto, SetMarker<M>> for Numbers<'_, E>
where
  M: Wire<Groto>,
  E: Encode<Groto, M> + NumberItem + Clone,
{
}

/// Under any marker of its element, so that a borrowed field can be read as an option says.
impl<'a, M, E> Decode<'a, Groto, ListMarker<M>> for Numbers<'a, E>
where
  M: Wire<Groto>,
  E: Decode<'a, Groto, M> + NumberItem + Clone,
{
  fn decode(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    <Self as ReadList<'a, Groto, M, E>>::read(r, E::null, |r, cx| E::decode(r, cx), cx)
  }
}

/// A packed list stays in the input and costs nothing. A stream is collected, because its sender
/// chose it: a view that walked a stream would let any sender make a loop over `get` quadratic.
impl<'a, M: Wire<Groto>, E: NumberItem + Clone> ReadList<'a, Groto, M, E> for Numbers<'a, E> {
  fn read<N, D>(
    r: &mut Reader<'a>,
    null: N,
    one: D,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError>
  where
    N: Fn() -> Option<E>,
    D: FnMut(&mut Reader<'a>, &mut DecodeCx<'_, Groto>) -> Result<E, DecodeError>,
  {
    struct Check;
    impl<X> Put<X> for Check {
      fn reserve(&mut self, _: usize) {}
      fn put(&mut self, _: X) -> Result<(), DecodeError> {
        Ok(())
      }
    }
    let start = r.pos();
    Groto::read_list::<M, _>(
      r,
      &mut Each {
        size: 0,
        null,
        one,
        put: Check,
      },
      cx,
    )?;
    // Every rule was checked above, so this second look at the head finds nothing new.
    let mut b = Reader::new(r.since(start)).sub()?;
    let (count, nulls) = header(&mut b, M::NULLABLE)?;
    let validity = if nulls {
      Some(b.take(count.div_ceil(8))?)
    } else {
      None
    };
    Ok(Numbers::packed(layout::<M>(), count, validity, b.rest()))
  }
  fn push(
    list: &mut Option<Self>,
    _: Record<'a>,
    item: E,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<(), DecodeError> {
    let list = list.get_or_insert_with(|| Numbers::collected(Vec::new()));
    cx.charge(uncharged(list) + 1, size_of::<E>())?;
    list.push(item);
    Ok(())
  }
  fn merge(
    mut list: Self,
    more: Self,
    _: Record<'a>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    cx.charge(uncharged(&list) + more.len(), size_of::<E>())?;
    for item in more.iter() {
      list.push(item)
    }
    Ok(list)
  }
}
/// How many numbers of a list are collected for the first time when one is added to it.
fn uncharged<E: NumberItem + Clone>(list: &Numbers<'_, E>) -> usize {
  if list.as_packed().is_some() {
    list.len()
  } else {
    0
  }
}
impl<E: NumberItem + Clone> EachRef<E> for Numbers<'_, E> {
  fn each<X>(&self, mut f: impl FnMut(&E) -> Result<(), X>) -> Result<(), X> {
    self.iter().try_for_each(|e| f(&e))
  }
}
impl<E: NumberItem + Clone> IntoOwnedList<Groto, E> for Numbers<'_, E> {
  fn len(&self) -> usize {
    Numbers::len(self)
  }
  fn each_owned(
    &self,
    _: &mut DecodeCx<'_, Groto>,
    push: impl FnMut(E) -> Result<(), DecodeError>,
  ) -> Result<(), DecodeError> {
    self.iter().try_for_each(push)
  }
}
impl<E> Keep<bool> for Numbers<'_, E> {
  fn keep(&mut self, _: &bool) -> Result<(), Edited> {
    Ok(())
  }
}
