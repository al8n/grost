//! The binary flavor's leaves, and its view of a list of numbers.
use crate::{grost::*, groto::*, lazy_values, vec_lists};
use core::marker::PhantomData;

impl Wire<Groto> for ScalarMarker<u32, Varint> {
  const WIRE_TYPE: Option<WireType> = Some(WireType::Varint);
}
impl Wire<Groto> for ScalarMarker<u32, Fixed32> {
  const WIRE_TYPE: Option<WireType> = Some(WireType::Fixed32);
  const FIXED: Option<usize> = Some(4);
  const MIN_LEN: usize = 4;
}
impl Wire<Groto> for StringMarker {
  const WIRE_TYPE: Option<WireType> = Some(WireType::Len);
}
impl<T: Message> Wire<Groto> for ObjectMarker<T> {
  const WIRE_TYPE: Option<WireType> = Some(WireType::Len);
}

/// A leaf is selected whole or not at all, so its partial codec is its codec.
#[macro_export]
macro_rules! leaf_partial_encode {
  ($f:ty, $m:ty, $ty:ty) => {
    impl PartialEncode<$f, $m> for $ty {
      fn partial_encoded_len(&self, _: &bool, cx: &mut SizeCx<'_, $f>) -> usize {
        <Self as Encode<$f, $m>>::encoded_len(self, cx)
      }
      fn partial_encode(
        &self,
        _: &bool,
        out: &mut <$f as Flavor>::Writer<'_>,
        cx: &mut WriteCx<'_, $f>,
      ) -> Result<(), EncodeError> {
        <Self as Encode<$f, $m>>::encode(self, out, cx)
      }
    }
  };
}
#[macro_export]
macro_rules! leaf_partial_decode {
  ($f:ty, $m:ty, $ty:ty) => {
    impl<'de> PartialDecode<'de, $f, $m> for $ty {
      fn partial_decode(
        r: &mut <$f as Flavor>::Reader<'de>,
        _: &bool,
        cx: &mut DecodeCx<'_, $f>,
      ) -> Result<Self, DecodeError> {
        <Self as Decode<'de, $f, $m>>::decode(r, cx)
      }
    }
  };
}

// --- u32
impl Encode<Groto, ScalarMarker<u32, Varint>> for u32 {
  fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
    varint_len(u64::from(*self))
  }
  fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    put_varint(out.buf, u64::from(*self));
    Ok(())
  }
}
impl<'de> Decode<'de, Groto, ScalarMarker<u32, Varint>> for u32 {
  fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    r.varint32()
  }
}
impl Encode<Groto, ScalarMarker<u32, Fixed32>> for u32 {
  fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
    4
  }
  fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    out.buf.extend_from_slice(&self.to_le_bytes());
    Ok(())
  }
}
impl<'de> Decode<'de, Groto, ScalarMarker<u32, Fixed32>> for u32 {
  fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    r.take(4)
      .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
  }
}
leaf_partial_encode!(Groto, ScalarMarker<u32, Varint>, u32);
leaf_partial_decode!(Groto, ScalarMarker<u32, Varint>, u32);
leaf_partial_encode!(Groto, ScalarMarker<u32, Fixed32>, u32);
leaf_partial_decode!(Groto, ScalarMarker<u32, Fixed32>, u32);
impl Forward<Groto, ScalarMarker<u32, Varint>> for u32 {}
impl Forward<Groto, ScalarMarker<u32, Fixed32>> for u32 {}

/// The one leaf here whose encoding differs by place: a varint behind an identifier, four bytes in
/// a packed list.
impl Shape<Groto> for u32 {
  type Value = ScalarMarker<u32, Varint>;
  type Single = ScalarMarker<u32, Varint>;
  type Element = ScalarMarker<u32, Fixed32>;
  const STREAM_ELEMENT: Option<WireType> = None;
  type Ref<'a> = u32;
  type PartialRef<'a> = u32;
  type PartialRefValue<'a> = u32;
  type ListRef<'a> = Numbers<'a, u32>;
  type NullListRef<'a> = Numbers<'a, Option<u32>>;
  type PartialListRef<'a> = Numbers<'a, u32>;
  type NullPartialListRef<'a> = Numbers<'a, Option<u32>>;
  lazy_values!(Groto);
  fn absent_ref<'a>() -> Option<u32>
  where
    Self: 'a,
  {
    None
  }
  fn absent_partial_ref<'a>() -> Option<u32>
  where
    Self: 'a,
  {
    None
  }
  fn decode_ref<'a>(r: &mut Reader<'a>, _: &mut DecodeCx<'_, Groto>) -> Result<u32, DecodeError>
  where
    Self: 'a,
  {
    r.varint32()
  }
  fn decode_ref_element<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<u32, DecodeError>
  where
    Self: 'a,
  {
    <u32 as Decode<'a, Groto, ScalarMarker<u32, Fixed32>>>::decode(r, cx)
  }
  fn decode_partial_ref<'a>(
    r: &mut Reader<'a>,
    _: &bool,
    _: &mut DecodeCx<'_, Groto>,
  ) -> Result<u32, DecodeError>
  where
    Self: 'a,
  {
    r.varint32()
  }
  fn decode_partial_ref_single<'a>(
    r: &mut Reader<'a>,
    _: &bool,
    _: &mut DecodeCx<'_, Groto>,
  ) -> Result<u32, DecodeError>
  where
    Self: 'a,
  {
    r.varint32()
  }
  fn decode_partial_ref_element<'a>(
    r: &mut Reader<'a>,
    _: &bool,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<u32, DecodeError>
  where
    Self: 'a,
  {
    <u32 as Shape<Groto>>::decode_ref_element(r, cx)
  }
}

// --- strings
impl Encode<Groto, StringMarker> for str {
  fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
    varint_len(self.len() as u64) + self.len()
  }
  fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    put_varint(out.buf, self.len() as u64);
    out.buf.extend_from_slice(self.as_bytes());
    Ok(())
  }
}
impl PartialEncode<Groto, StringMarker> for str {
  fn partial_encoded_len(&self, _: &bool, cx: &mut SizeCx<'_, Groto>) -> usize {
    self.encoded_len(cx)
  }
  fn partial_encode(
    &self,
    _: &bool,
    out: &mut Out<'_>,
    cx: &mut WriteCx<'_, Groto>,
  ) -> Result<(), EncodeError> {
    self.encode(out, cx)
  }
}
impl Encode<Groto, StringMarker> for String {
  fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    self.as_str().encoded_len(cx)
  }
  fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    self.as_str().encode(out, cx)
  }
}
impl<'de> Decode<'de, Groto, StringMarker> for &'de str {
  fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let mut s = r.sub()?;
    core::str::from_utf8(s.rest()).map_err(|_| "utf-8")
  }
}
impl<'de> Decode<'de, Groto, StringMarker> for String {
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    <&'de str as Decode<'de, Groto, StringMarker>>::decode(r, cx).map(String::from)
  }
}
leaf_partial_encode!(Groto, StringMarker, String);
leaf_partial_decode!(Groto, StringMarker, String);
impl Forward<Groto, StringMarker> for &str {}
impl IntoOwnedShape<Groto, String> for &str {
  fn to_owned_shape(&self, _: &mut DecodeCx<'_, Groto>) -> Result<String, DecodeError> {
    Ok(String::from(*self))
  }
}
impl Shape<Groto> for String {
  type Value = StringMarker;
  type Single = StringMarker;
  type Element = StringMarker;
  const STREAM_ELEMENT: Option<WireType> = None;
  type Ref<'a> = &'a str;
  type PartialRef<'a> = &'a str;
  type PartialRefValue<'a> = &'a str;
  vec_lists!();
  lazy_values!(Groto);
  fn absent_ref<'a>() -> Option<&'a str>
  where
    Self: 'a,
  {
    None
  }
  fn absent_partial_ref<'a>() -> Option<&'a str>
  where
    Self: 'a,
  {
    None
  }
  fn decode_ref<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<&'a str, DecodeError>
  where
    Self: 'a,
  {
    <&'a str as Decode<'a, Groto, StringMarker>>::decode(r, cx)
  }
  fn decode_ref_element<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<&'a str, DecodeError>
  where
    Self: 'a,
  {
    <Self as Shape<Groto>>::decode_ref(r, cx)
  }
  fn decode_partial_ref<'a>(
    r: &mut Reader<'a>,
    _: &bool,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<&'a str, DecodeError>
  where
    Self: 'a,
  {
    <Self as Shape<Groto>>::decode_ref(r, cx)
  }
  fn decode_partial_ref_single<'a>(
    r: &mut Reader<'a>,
    _: &bool,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<&'a str, DecodeError>
  where
    Self: 'a,
  {
    <Self as Shape<Groto>>::decode_ref(r, cx)
  }
  fn decode_partial_ref_element<'a>(
    r: &mut Reader<'a>,
    _: &bool,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<&'a str, DecodeError>
  where
    Self: 'a,
  {
    <Self as Shape<Groto>>::decode_ref(r, cx)
  }
}

// --- the view of a list of numbers
/// `E` is `u32`, or `Option<u32>` when the element is nullable. Nothing is allocated. How the
/// numbers stand in the input is a run-time fact, so a field has one borrowed type whatever its
/// delivery.
#[derive(Clone, Copy, Debug)]
pub struct Numbers<'a, E> {
  count: usize,
  data: Data<'a>,
  _e: PhantomData<fn() -> E>,
}
#[derive(Clone, Copy, Debug)]
enum Data<'a> {
  /// One packed record: the dense values, and the bitmap if something is null.
  Packed {
    validity: Option<&'a [u8]>,
    values: &'a [u8],
  },
  /// A stream, or several records that a policy added up: the stretch from the first to the last.
  Scattered(Record<'a>),
}
/// What one slot is. `Single` is its marker in a stream, so that the walk asks the one classifier.
pub trait Slot: Copy {
  type Single: Wire<Groto>;
  fn slot(value: Option<u32>) -> Option<Self>;
}
impl Slot for u32 {
  type Single = ScalarMarker<u32, Varint>;
  fn slot(value: Option<u32>) -> Option<u32> {
    value
  }
}
impl Slot for Option<u32> {
  type Single = NullMarker<ScalarMarker<u32, Varint>>;
  fn slot(value: Option<u32>) -> Option<Option<u32>> {
    Some(value)
  }
}

fn le(b: &[u8]) -> Option<u32> {
  b.try_into().ok().map(u32::from_le_bytes)
}
impl<'a, E: Slot> Numbers<'a, E> {
  pub fn len(&self) -> usize {
    self.count
  }
  /// One pass, in every form.
  pub fn iter(&self) -> NumbersIter<'a, E> {
    let (run, stretch) = match self.data {
      Data::Packed { validity, values } => (
        Run {
          validity,
          at: 0,
          count: self.count,
          values: Reader::new(values),
        },
        None,
      ),
      Data::Scattered(all) => (
        Run {
          validity: None,
          at: 0,
          count: 0,
          values: Reader::new(&[]),
        },
        Some((Reader::new(&all.body[all.start..all.end]), all.tag)),
      ),
    };
    NumbersIter {
      left: self.count,
      run,
      stretch,
      _e: PhantomData,
    }
  }
  /// Constant time when packed. Otherwise it walks to the element.
  pub fn get(&self, i: usize) -> Option<E> {
    if i >= self.count {
      return None;
    }
    match self.data {
      Data::Packed { validity, values } => {
        E::slot(is_valid(validity, i).then_some(le(values.get(i * 4..i * 4 + 4)?)?))
      }
      Data::Scattered(_) => self.iter().nth(i),
    }
  }
}
impl<'a> Numbers<'a, Option<u32>> {
  /// Arrow's two parts. `None`: the list came as a stream, and has no such parts.
  pub fn parts(&self) -> Option<(Option<&'a [u8]>, Numbers<'a, u32>)> {
    let Data::Packed { validity, values } = self.data else {
      return None;
    };
    Some((
      validity,
      Numbers {
        count: self.count,
        data: Data::Packed {
          validity: None,
          values,
        },
        _e: PhantomData,
      },
    ))
  }
}
/// One packed record while it is read.
struct Run<'a> {
  validity: Option<&'a [u8]>,
  at: usize,
  count: usize,
  values: Reader<'a>,
}
impl<'a> Run<'a> {
  fn of(mut b: Reader<'a>, nullable: bool) -> Result<Self, DecodeError> {
    let (count, nulls) = header(&mut b, nullable)?;
    let validity = if nulls {
      Some(b.take(count.div_ceil(8))?)
    } else {
      None
    };
    Ok(Run {
      validity,
      at: 0,
      count,
      values: b,
    })
  }
}
pub struct NumbersIter<'a, E> {
  left: usize,
  run: Run<'a>,
  stretch: Option<(Reader<'a>, u32)>,
  _e: PhantomData<fn() -> E>,
}
impl<E: Slot> Iterator for NumbersIter<'_, E> {
  type Item = E;
  fn next(&mut self) -> Option<E> {
    self.left = self.left.checked_sub(1)?;
    loop {
      if self.run.at < self.run.count {
        let i = self.run.at;
        self.run.at += 1;
        return E::slot(
          is_valid(self.run.validity, i).then_some(le(self.run.values.take(4).ok()?)?),
        );
      }
      let (rest, tag) = self.stretch.as_mut()?;
      let key = rest.key().ok()??;
      let form = if key.tag == *tag {
        list_form::<E::Single>(key)
      } else {
        None
      };
      match form {
        Some(Form::Element) => return E::slot(Some(rest.varint32().ok()?)),
        Some(Form::NullElement) => {
          rest.skip(key).ok()?;
          return E::slot(None);
        }
        Some(Form::Packed) => {
          self.run = Run::of(rest.sub().ok()?, <E::Single as Marker>::NULLABLE).ok()?
        }
        _ => rest.skip(key).ok()?,
      }
    }
  }
}
impl<E: Slot> EachRef<E> for Numbers<'_, E> {
  fn each<X>(&self, mut f: impl FnMut(&E) -> Result<(), X>) -> Result<(), X> {
    self.iter().try_for_each(|e| f(&e))
  }
}
impl<'a, M: Wire<Groto>, R: Slot> ReadList<'a, Groto, M, R> for Numbers<'a, R> {
  fn read<N, D>(
    r: &mut Reader<'a>,
    null: N,
    one: D,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError>
  where
    N: Fn() -> Option<R>,
    D: FnMut(&mut Reader<'a>, &mut DecodeCx<'_, Groto>) -> Result<R, DecodeError>,
  {
    struct Check;
    impl<X> Put<X> for Check {
      fn reserve(&mut self, _: usize) {}
      fn put(&mut self, _: X) -> Result<(), DecodeError> {
        Ok(())
      }
    }
    let start = r.pos();
    // `size: 0`: a view charges nothing to the element-memory budget.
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
    // Checked above, so the second look at the head cannot fail; it needs no `unsafe` and no panic.
    let mut run = Run::of(Reader::new(r.since(start)).sub()?, M::NULLABLE)?;
    Ok(Numbers {
      count: run.count,
      data: Data::Packed {
        validity: run.validity,
        values: run.values.rest(),
      },
      _e: PhantomData,
    })
  }
  /// The view grows over the record. Whatever stands between two of them is skipped when it is
  /// read.
  fn push(
    list: &mut Option<Self>,
    all: Record<'a>,
    _: R,
    _: &mut DecodeCx<'_, Groto>,
  ) -> Result<(), DecodeError> {
    let count = list.as_ref().map_or(0, |l| l.count) + 1;
    *list = Some(Numbers {
      count,
      data: Data::Scattered(all),
      _e: PhantomData,
    });
    Ok(())
  }
  fn merge(list: Self, more: Self, all: Record<'a>) -> Self {
    Numbers {
      count: list.count + more.count,
      data: Data::Scattered(all),
      _e: PhantomData,
    }
  }
}
macro_rules! numbers { ($e:ty, $m:ty) => {
  impl Encode<Groto, ListMarker<$m>> for Numbers<'_, $e> {
    fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
      match self.data {
        Data::Packed { validity, values } => { let t = head(<$m as Marker>::NULLABLE, self.count, validity).len() + values.len(); varint_len(t as u64) + t }
        // a product would size and write each element as it walks; this one collects
        Data::Scattered(_) => <Vec<$e> as Encode<Groto, ListMarker<$m>>>::encoded_len(&self.iter().collect(), cx),
      }
    }
    fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
      let (validity, values) = match self.data {
        Data::Packed { validity, values } => (validity, values),
        Data::Scattered(_) => return <Vec<$e> as Encode<Groto, ListMarker<$m>>>::encode(&self.iter().collect(), out, cx),
      };
      let head = head(<$m as Marker>::NULLABLE, self.count, validity);
      put_varint(out.buf, (head.len() + values.len()) as u64);
      out.buf.extend_from_slice(&head);
      out.buf.extend_from_slice(values); // strict decoding made these bytes canonical
      Ok(())
    }
  }
  leaf_partial_encode!(Groto, ListMarker<$m>, Numbers<'_, $e>);
  impl Forward<Groto, ListMarker<$m>> for Numbers<'_, $e> {}
  impl Encode<Groto, SetMarker<$m>> for Numbers<'_, $e> {
    fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize { <Self as Encode<Groto, ListMarker<$m>>>::encoded_len(self, cx) }
    fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> { <Self as Encode<Groto, ListMarker<$m>>>::encode(self, out, cx) }
  }
  leaf_partial_encode!(Groto, SetMarker<$m>, Numbers<'_, $e>);
  impl Forward<Groto, SetMarker<$m>> for Numbers<'_, $e> {}
} }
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
numbers!(u32, ScalarMarker<u32, Fixed32>);
numbers!(Option<u32>, NullMarker<ScalarMarker<u32, Fixed32>>);
impl<E: Slot> IntoOwnedList<Groto, E> for Numbers<'_, E> {
  fn len(&self) -> usize {
    self.count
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
