//! `Json`, a text flavor. A list is one array, a map is one object, a null is `null`, and no text is
//! escaped on the way out. It shows that the traits take a second flavor from another crate.

use core::convert::Infallible;
use grost_proto::{
  codec::{Decode, Elements, Encode, Entries, ItemWriter, PartialDecode, PartialEncode},
  context::{Common, DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, Edited, EncodeError, Rejected},
  flavor::Flavor,
  marker::{ScalarMarker, StringMarker, Wire},
  numbers::NumberItem,
  shape::{Encodable, IntoOwnedShape, Keep, Shape},
};
use std::{borrow::Cow, string::String, vec::Vec};

/// The flavor.
#[derive(Debug, Clone, Copy, Default)]
pub struct Json;

/// The encoding of a number: its digits.
pub enum Number {}

/// Reads a text from front to back.
pub struct Reader<'de> {
  input: &'de [u8],
  at: usize,
}

/// A text that does not stand as it has to.
fn refused(reason: &'static str, at: usize) -> DecodeError {
  DecodeError::new(DecodeErrorKind::Rejected(Rejected::new(reason)), at)
}

impl<'de> Reader<'de> {
  fn rest(&self) -> &'de [u8] {
    &self.input[self.at..]
  }

  fn eat(&mut self, byte: u8) -> bool {
    let there = self.rest().first() == Some(&byte);
    self.at += usize::from(there);
    there
  }

  fn want(&mut self, byte: u8) -> Result<(), DecodeError> {
    if self.eat(byte) {
      Ok(())
    } else {
      Err(refused("syntax", self.at))
    }
  }

  fn null(&mut self) -> bool {
    let there = self.rest().starts_with(b"null");
    if there {
      self.at += 4;
    }
    there
  }

  /// What stands between two quotes, escapes and all.
  fn quoted(&mut self) -> Result<&'de str, DecodeError> {
    self.want(b'"')?;
    let start = self.at;
    loop {
      match self.rest().first() {
        Some(b'"') => break,
        Some(b'\\') if self.rest().len() > 1 => self.at += 2,
        Some(_) => self.at += 1,
        None => return Err(refused("syntax", self.at)),
      }
    }
    let text = &self.input[start..self.at];
    self.at += 1;
    core::str::from_utf8(text).map_err(|_| DecodeError::new(DecodeErrorKind::InvalidUtf8, start))
  }

  /// A text as it is meant: the input can lend it where no escape stands in it.
  fn text(&mut self) -> Result<&'de str, DecodeError> {
    let at = self.at;
    let text = self.quoted()?;
    if text.contains('\\') {
      return Err(refused("an escape", at));
    }
    Ok(text)
  }

  fn digits<N: core::str::FromStr>(&mut self) -> Result<N, DecodeError> {
    let at = self.at;
    let count = self
      .rest()
      .iter()
      .take_while(|byte| byte.is_ascii_digit())
      .count();
    self.at += count;
    core::str::from_utf8(&self.input[at..self.at])
      .ok()
      .and_then(|digits| digits.parse().ok())
      .ok_or(refused("a number", at))
  }
}

fn array<'e, M, E, W, I>(
  items: I,
  how: &W,
  out: &mut String,
  cx: &mut WriteCx<'_, Json>,
) -> Result<(), EncodeError>
where
  M: Wire<Json>,
  E: ?Sized + 'e,
  W: ItemWriter<Json, M, E>,
  I: Iterator<Item = &'e E>,
{
  out.push('[');
  for (i, item) in items.enumerate() {
    if i > 0 {
      out.push(',');
    }
    how.write(item, out, cx)?;
  }
  out.push(']');
  Ok(())
}

fn object<'e, KM, VM, K, V, W, I>(
  entries: I,
  how: &W,
  out: &mut String,
  cx: &mut WriteCx<'_, Json>,
) -> Result<(), EncodeError>
where
  KM: Wire<Json>,
  VM: Wire<Json>,
  K: Encode<Json, KM> + 'e,
  V: 'e,
  W: ItemWriter<Json, VM, V>,
  I: Iterator<Item = (&'e K, &'e V)>,
{
  out.push('{');
  for (i, (key, value)) in entries.enumerate() {
    if i > 0 {
      out.push(',');
    }
    <K as Encode<Json, KM>>::encode(key, out, cx)?;
    out.push(':');
    how.write(value, out, cx)?;
  }
  out.push('}');
  Ok(())
}

impl Flavor for Json {
  type WireType = ();
  type Context = Common;
  type Reader<'de> = Reader<'de>;
  type Writer<'b> = String;
  /// A text has no view of its numbers: they are collected.
  type NumberList<'a, E: NumberItem + 'a> = Vec<E>;
  /// An array is never in pieces.
  type Record<'de> = Infallible;

  const NAME: &'static str = "json";
  const LIST: () = ();
  const MAP: () = ();

  fn reader(input: &[u8]) -> Reader<'_> {
    Reader { input, at: 0 }
  }

  fn offset(r: &Reader<'_>) -> usize {
    r.at
  }

  fn null_len<M: Wire<Self>>() -> usize {
    4
  }

  fn write_null<M: Wire<Self>>(out: &mut String) -> Result<(), EncodeError> {
    out.push_str("null");
    Ok(())
  }

  /// A text flavor has no use for a length ahead of time: it counts what it writes.
  fn list_len<'e, M, E, W, I>(items: I, how: &W, cx: &mut SizeCx<'_, Self>) -> usize
  where
    M: Wire<Self>,
    E: ?Sized + 'e,
    W: ItemWriter<Self, M, E>,
    I: Iterator<Item = &'e E> + Clone,
  {
    let mut out = String::new();
    let written = array::<M, E, W, I>(items, how, &mut out, &mut WriteCx::new(cx.context()));
    assert!(written.is_ok());
    out.len()
  }

  fn write_list<'e, M, E, W, I>(
    items: I,
    how: &W,
    out: &mut String,
    cx: &mut WriteCx<'_, Self>,
  ) -> Result<(), EncodeError>
  where
    M: Wire<Self>,
    E: ?Sized + 'e,
    W: ItemWriter<Self, M, E>,
    I: Iterator<Item = &'e E> + Clone,
  {
    array::<M, E, W, I>(items, how, out, cx)
  }

  fn read_list<'de, M, S>(
    r: &mut Reader<'de>,
    sink: &mut S,
    cx: &mut DecodeCx<'_, Self>,
  ) -> Result<(), DecodeError>
  where
    M: Wire<Self>,
    S: Elements<'de, Self>,
  {
    r.want(b'[')?;
    // Nobody knows how many there are.
    sink.begin(None, r.at, cx)?;
    if r.eat(b']') {
      return Ok(());
    }
    loop {
      let at = r.at;
      if r.null() {
        sink.null(at, cx)?;
      } else {
        sink.value(r, cx)?;
      }
      if r.eat(b']') {
        return Ok(());
      }
      r.want(b',')?;
    }
  }

  fn map_len<'e, KM, VM, K, V, W, I>(entries: I, how: &W, cx: &mut SizeCx<'_, Self>) -> usize
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    K: Encode<Self, KM> + 'e,
    V: 'e,
    W: ItemWriter<Self, VM, V>,
    I: Iterator<Item = (&'e K, &'e V)> + Clone,
  {
    let mut out = String::new();
    let cx = &mut WriteCx::new(cx.context());
    let written = object::<KM, VM, K, V, W, I>(entries, how, &mut out, cx);
    assert!(written.is_ok());
    out.len()
  }

  fn write_map<'e, KM, VM, K, V, W, I>(
    entries: I,
    how: &W,
    out: &mut String,
    cx: &mut WriteCx<'_, Self>,
  ) -> Result<(), EncodeError>
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    K: Encode<Self, KM> + 'e,
    V: 'e,
    W: ItemWriter<Self, VM, V>,
    I: Iterator<Item = (&'e K, &'e V)> + Clone,
  {
    object::<KM, VM, K, V, W, I>(entries, how, out, cx)
  }

  fn read_map<'de, KM, VM, S>(
    r: &mut Reader<'de>,
    sink: &mut S,
    cx: &mut DecodeCx<'_, Self>,
  ) -> Result<(), DecodeError>
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    S: Entries<'de, Self>,
  {
    r.want(b'{')?;
    sink.begin(None, r.at, cx)?;
    if r.eat(b'}') {
      return Ok(());
    }
    loop {
      sink.key(r, cx)?;
      r.want(b':')?;
      let at = r.at;
      if r.null() {
        sink.null(at, cx)?;
      } else {
        sink.value(r, cx)?;
      }
      if r.eat(b'}') {
        return Ok(());
      }
      r.want(b',')?;
    }
  }
}

/// A leaf has no parts, so its partial codec is its codec.
macro_rules! partial_encode {
  ($marker:ty, $ty:ty) => {
    impl PartialEncode<Json, $marker> for $ty {
      fn partial_encoded_len(&self, _: &(), cx: &mut SizeCx<'_, Json>) -> usize {
        <Self as Encode<Json, $marker>>::encoded_len(self, cx)
      }

      fn partial_encode(
        &self,
        _: &(),
        out: &mut String,
        cx: &mut WriteCx<'_, Json>,
      ) -> Result<(), EncodeError> {
        <Self as Encode<Json, $marker>>::encode(self, out, cx)
      }
    }
  };
}

macro_rules! partial_decode {
  ($marker:ty, $ty:ty) => {
    impl<'de> PartialDecode<'de, Json, $marker> for $ty {
      fn partial_decode(
        r: &mut Reader<'de>,
        _: &(),
        cx: &mut DecodeCx<'_, Json>,
      ) -> Result<Self, DecodeError> {
        <Self as Decode<'de, Json, $marker>>::decode(r, cx)
      }

      fn partial_merge(
        self,
        r: &mut Reader<'de>,
        _: &(),
        cx: &mut DecodeCx<'_, Json>,
      ) -> Result<Self, DecodeError> {
        <Self as Decode<'de, Json, $marker>>::decode(r, cx)
      }
    }
  };
}

/// What a type borrows as, and how that is read: it has one form, wherever it stands.
macro_rules! shape {
  ($ty:ty, $marker:ty, <$l:lifetime> $borrowed:ty, |$r:ident| $read:expr) => {
    impl Encodable<Json> for $ty {
      type Value = $marker;
      type Single = $marker;
      type Element = $marker;
      const STREAM_ELEMENT: Option<()> = None;
    }

    impl Shape<Json> for $ty {
      const MERGES: bool = false;

      type Ref<$l>
        = $borrowed
      where
        Self: $l;
      type PartialRef<$l>
        = $borrowed
      where
        Self: $l;
      type PartialRefValue<$l>
        = $borrowed
      where
        Self: $l;
      type ListRef<$l>
        = Vec<$borrowed>
      where
        Self: $l;
      type NullListRef<$l>
        = Vec<Option<$borrowed>>
      where
        Self: $l;
      type PartialListRef<$l>
        = Vec<$borrowed>
      where
        Self: $l;
      type NullPartialListRef<$l>
        = Vec<Option<$borrowed>>
      where
        Self: $l;

      fn decode_ref<$l>(
        $r: &mut Reader<$l>,
        _: &mut DecodeCx<'_, Json>,
      ) -> Result<$borrowed, DecodeError>
      where
        Self: $l,
      {
        $read
      }

      fn decode_ref_element<$l>(
        $r: &mut Reader<$l>,
        _: &mut DecodeCx<'_, Json>,
      ) -> Result<$borrowed, DecodeError>
      where
        Self: $l,
      {
        $read
      }

      fn decode_partial_ref<$l>(
        $r: &mut Reader<$l>,
        _: &(),
        _: &mut DecodeCx<'_, Json>,
      ) -> Result<$borrowed, DecodeError>
      where
        Self: $l,
      {
        $read
      }

      fn decode_partial_ref_single<$l>(
        $r: &mut Reader<$l>,
        _: &(),
        _: &mut DecodeCx<'_, Json>,
      ) -> Result<$borrowed, DecodeError>
      where
        Self: $l,
      {
        $read
      }

      fn decode_partial_ref_element<$l>(
        $r: &mut Reader<$l>,
        _: &(),
        _: &mut DecodeCx<'_, Json>,
      ) -> Result<$borrowed, DecodeError>
      where
        Self: $l,
      {
        $read
      }
    }
  };
}

macro_rules! number {
  ($($ty:ty),*) => {$(
    impl Wire<Json> for ScalarMarker<$ty, Number> {
      const WIRE_TYPE: Option<()> = Some(());
    }

    impl Encode<Json, ScalarMarker<$ty, Number>> for $ty {
      fn encoded_len(&self, _: &mut SizeCx<'_, Json>) -> usize {
        self.to_string().len()
      }

      fn encode(&self, out: &mut String, _: &mut WriteCx<'_, Json>) -> Result<(), EncodeError> {
        out.push_str(&self.to_string());
        Ok(())
      }
    }

    impl<'de> Decode<'de, Json, ScalarMarker<$ty, Number>> for $ty {
      fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Json>) -> Result<Self, DecodeError> {
        r.digits()
      }

      fn merge(self, r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Json>) -> Result<Self, DecodeError> {
        <Self as Decode<'de, Json, ScalarMarker<$ty, Number>>>::decode(r, cx)
      }
    }

    partial_encode!(ScalarMarker<$ty, Number>, $ty);
    partial_decode!(ScalarMarker<$ty, Number>, $ty);
    shape!($ty, ScalarMarker<$ty, Number>, <'a> $ty, |r| r.digits());
  )*};
}
number!(u32, u64);

impl Wire<Json> for StringMarker {
  const WIRE_TYPE: Option<()> = Some(());
}

/// A borrowed text of this flavor: what stands between its quotes, where an escape stays one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JsonStr<'a>(pub &'a str);

impl Encode<Json, StringMarker> for str {
  fn encoded_len(&self, _: &mut SizeCx<'_, Json>) -> usize {
    self.len() + 2
  }

  fn encode(&self, out: &mut String, _: &mut WriteCx<'_, Json>) -> Result<(), EncodeError> {
    out.push('"');
    out.push_str(self);
    out.push('"');
    Ok(())
  }
}
partial_encode!(StringMarker, str);

/// What is written as a `str` is.
macro_rules! written_text {
  ($($ty:ty: |$text:ident| $as_str:expr;)*) => {$(
    impl Encode<Json, StringMarker> for $ty {
      fn encoded_len(&self, cx: &mut SizeCx<'_, Json>) -> usize {
        let $text = self;
        <str as Encode<Json, StringMarker>>::encoded_len($as_str, cx)
      }

      fn encode(&self, out: &mut String, cx: &mut WriteCx<'_, Json>) -> Result<(), EncodeError> {
        let $text = self;
        <str as Encode<Json, StringMarker>>::encode($as_str, out, cx)
      }
    }

    partial_encode!(StringMarker, $ty);
  )*};
}
written_text! {
  String: |text| text;
  Cow<'_, str>: |text| text;
  JsonStr<'_>: |text| text.0;
}

impl Encodable<Json> for str {
  type Value = StringMarker;
  type Single = StringMarker;
  type Element = StringMarker;
  const STREAM_ELEMENT: Option<()> = None;
}

impl Encodable<Json> for Cow<'_, str> {
  type Value = StringMarker;
  type Single = StringMarker;
  type Element = StringMarker;
  const STREAM_ELEMENT: Option<()> = None;
}

impl<'de: 'a, 'a> Decode<'de, Json, StringMarker> for &'a str {
  fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Json>) -> Result<Self, DecodeError> {
    r.text()
  }

  fn merge(self, r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Json>) -> Result<Self, DecodeError> {
    <Self as Decode<'de, Json, StringMarker>>::decode(r, cx)
  }
}

impl<'de> Decode<'de, Json, StringMarker> for String {
  fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Json>) -> Result<Self, DecodeError> {
    r.text().map(String::from)
  }

  fn merge(self, r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Json>) -> Result<Self, DecodeError> {
    <Self as Decode<'de, Json, StringMarker>>::decode(r, cx)
  }
}
partial_decode!(StringMarker, String);

impl Keep<()> for JsonStr<'_> {
  fn keep(&mut self, _: &()) -> Result<(), Edited> {
    Ok(())
  }
}

impl IntoOwnedShape<Json, String> for JsonStr<'_> {
  fn to_owned_shape(&self, _: &mut DecodeCx<'_, Json>) -> Result<String, DecodeError> {
    Ok(String::from(self.0))
  }
}

shape!(String, StringMarker, <'a> JsonStr<'a>, |r| r.quoted().map(JsonStr));
