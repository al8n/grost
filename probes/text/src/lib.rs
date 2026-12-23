//! A small text flavor, in a crate of its own: it adds impls for its own `Json`, and touches
//! neither the traits nor the containers.
//!
//! A probe: nothing in it ships.
use core::str::FromStr;
use traits::{
  grost::*, labelled::BytesMarker, lazy_values, leaf_partial_decode, leaf_partial_encode,
  number_shape, numbers::NumberItem, vec_lists,
};

#[derive(Clone, Copy, Default, Debug)]
pub struct Json;
pub struct Number;
pub struct Reader<'de> {
  buf: &'de [u8],
  pos: usize,
}
impl<'de> Reader<'de> {
  fn ws(&mut self) {
    while self
      .buf
      .get(self.pos)
      .is_some_and(|b| b.is_ascii_whitespace())
    {
      self.pos += 1
    }
  }
  pub fn peek(&mut self) -> Option<u8> {
    self.ws();
    self.buf.get(self.pos).copied()
  }
  pub fn eat(&mut self, b: u8) -> bool {
    if self.peek() == Some(b) {
      self.pos += 1;
      true
    } else {
      false
    }
  }
  pub fn want(&mut self, b: u8) -> Result<(), DecodeError> {
    if self.eat(b) { Ok(()) } else { Err("syntax") }
  }
  pub fn null(&mut self) -> bool {
    self.ws();
    if self.buf[self.pos..].starts_with(b"null") {
      self.pos += 4;
      true
    } else {
      false
    }
  }
  pub fn raw_str(&mut self) -> Result<&'de str, DecodeError> {
    self.want(b'"')?;
    let start = self.pos;
    while let Some(&b) = self.buf.get(self.pos) {
      match b {
        b'"' => {
          let s = &self.buf[start..self.pos];
          self.pos += 1;
          return core::str::from_utf8(s).map_err(|_| "utf-8");
        }
        b'\\' => self.pos += 2,
        _ => self.pos += 1,
      }
    }
    Err("end of input")
  }
  pub fn number<N: FromStr>(&mut self) -> Result<N, DecodeError> {
    self.ws();
    let start = self.pos;
    while self.buf.get(self.pos).is_some_and(|b| b.is_ascii_digit()) {
      self.pos += 1
    }
    core::str::from_utf8(&self.buf[start..self.pos])
      .ok()
      .and_then(|s| s.parse().ok())
      .ok_or("number")
  }
}
/// A borrowed JSON string, as it stands between its quotes: an escape stays an escape.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct JsonStr<'a>(pub &'a str);

fn items<'e, M, E, W, I>(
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
  for (i, e) in items.enumerate() {
    if i > 0 {
      out.push(',')
    }
    how.write(e, out, cx)?
  }
  out.push(']');
  Ok(())
}
impl Flavor for Json {
  type WireType = ();
  type Context = ();
  type Reader<'de> = Reader<'de>;
  type Writer<'b> = String;
  /// JSON has no streams: a list is one array.
  type Record<'de> = core::convert::Infallible;
  type NumberList<'a, E: NumberItem + 'a> = Vec<E>;
  const NAME: &'static str = "json";
  const LIST: () = ();
  const MAP: () = ();
  fn reader<'de>(input: &'de [u8]) -> Reader<'de> {
    Reader { buf: input, pos: 0 }
  }
  fn null_len<M: Wire<Self>>() -> usize {
    4
  }
  fn write_null<M: Wire<Self>>(out: &mut String) -> Result<(), EncodeError> {
    out.push_str("null");
    Ok(())
  }

  /// A text flavor has no use for a length ahead of time: it counts what it writes.
  fn list_len<'e, M, E, W, I>(entries: I, how: &W, cx: &mut SizeCx<'_, Self>) -> usize
  where
    M: Wire<Self>,
    E: ?Sized + 'e,
    W: ItemWriter<Self, M, E>,
    I: Iterator<Item = &'e E> + Clone,
  {
    let mut s = String::new();
    let _ = items::<M, E, W, I>(entries, how, &mut s, &mut WriteCx { ctx: cx.ctx });
    s.len()
  }
  fn write_list<'e, M, E, W, I>(
    entries: I,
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
    items::<M, E, W, I>(entries, how, out, cx)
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
    sink.begin(None, cx)?;
    if r.eat(b']') {
      return Ok(());
    }
    loop {
      if r.null() {
        sink.null()?
      } else {
        sink.value(r, cx)?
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
    let mut s = String::new();
    let _ =
      Self::write_map::<KM, VM, K, V, W, I>(entries, how, &mut s, &mut WriteCx { ctx: cx.ctx });
    s.len()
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
    out.push('{');
    for (i, (k, v)) in entries.enumerate() {
      if i > 0 {
        out.push(',')
      }
      <K as Encode<Self, KM>>::encode(k, out, cx)?;
      out.push(':');
      how.write(v, out, cx)?;
    }
    out.push('}');
    Ok(())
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
    sink.begin(None, cx)?;
    if r.eat(b'}') {
      return Ok(());
    }
    loop {
      sink.key(r, cx)?;
      r.want(b':')?;
      if r.null() {
        sink.null()?
      } else {
        sink.value(r, cx)?
      }
      if r.eat(b'}') {
        return Ok(());
      }
      r.want(b',')?;
    }
  }
}

// --- leaves: other encodings, another borrowed string
impl Wire<Json> for StringMarker {
  const WIRE_TYPE: Option<()> = Some(());
}
impl<T: Message> Wire<Json> for ObjectMarker<T> {
  const WIRE_TYPE: Option<()> = Some(());
}
macro_rules! json_number { ($($ty:ty),*) => {$(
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
      r.number()
    }
  }
  leaf_partial_encode!(Json, ScalarMarker<$ty, Number>, $ty);
  leaf_partial_decode!(Json, ScalarMarker<$ty, Number>, $ty);
  impl Forward<Json, ScalarMarker<$ty, Number>> for $ty {}
  number_shape!(
    Json,
    $ty,
    ScalarMarker<$ty, Number>,
    ScalarMarker<$ty, Number>,
    ScalarMarker<$ty, Number>
  );
)*} }
json_number!(u32, u64);
impl Encode<Json, StringMarker> for JsonStr<'_> {
  fn encoded_len(&self, _: &mut SizeCx<'_, Json>) -> usize {
    self.0.len() + 2
  }
  fn encode(&self, out: &mut String, _: &mut WriteCx<'_, Json>) -> Result<(), EncodeError> {
    out.push('"');
    out.push_str(self.0);
    out.push('"');
    Ok(())
  }
}
leaf_partial_encode!(Json, StringMarker, JsonStr<'_>);
impl Forward<Json, StringMarker> for JsonStr<'_> {}
impl Keep<bool> for JsonStr<'_> {
  fn keep(&mut self, _: &bool) -> Result<(), Edited> {
    Ok(())
  }
}
/// The texts here need no escape.
impl Encode<Json, StringMarker> for str {
  fn encoded_len(&self, _: &mut SizeCx<'_, Json>) -> usize {
    self.len() + 2
  }
  fn encode(&self, out: &mut String, cx: &mut WriteCx<'_, Json>) -> Result<(), EncodeError> {
    <JsonStr<'_> as Encode<Json, StringMarker>>::encode(&JsonStr(self), out, cx)
  }
}
impl Encode<Json, StringMarker> for String {
  fn encoded_len(&self, cx: &mut SizeCx<'_, Json>) -> usize {
    <str as Encode<Json, StringMarker>>::encoded_len(self, cx)
  }
  fn encode(&self, out: &mut String, cx: &mut WriteCx<'_, Json>) -> Result<(), EncodeError> {
    <str as Encode<Json, StringMarker>>::encode(self, out, cx)
  }
}
/// An input can lend a text only where it stands without an escape.
impl<'de: 'a, 'a> Decode<'de, Json, StringMarker> for &'a str {
  fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Json>) -> Result<Self, DecodeError> {
    let raw = r.raw_str()?;
    if raw.contains('\\') {
      return Err("an escape in a borrowed text");
    }
    Ok(raw)
  }
}
impl<'de> Decode<'de, Json, StringMarker> for String {
  fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Json>) -> Result<Self, DecodeError> {
    r.raw_str().map(String::from)
  }
}
leaf_partial_encode!(Json, StringMarker, str);
leaf_partial_encode!(Json, StringMarker, String);
leaf_partial_decode!(Json, StringMarker, String);
impl IntoOwnedShape<Json, String> for JsonStr<'_> {
  fn to_owned_shape(&self, _: &mut DecodeCx<'_, Json>) -> Result<String, DecodeError> {
    Ok(self.0.into())
  }
}

// Bytes are written in hexadecimal digits, so no input can lend them.
impl Wire<Json> for BytesMarker {
  const WIRE_TYPE: Option<()> = Some(());
}
impl Encode<Json, BytesMarker> for [u8] {
  fn encoded_len(&self, _: &mut SizeCx<'_, Json>) -> usize {
    2 * self.len() + 2
  }
  fn encode(&self, out: &mut String, _: &mut WriteCx<'_, Json>) -> Result<(), EncodeError> {
    out.push('"');
    for byte in self {
      out.push_str(&format!("{byte:02x}"));
    }
    out.push('"');
    Ok(())
  }
}
leaf_partial_encode!(Json, BytesMarker, [u8]);

impl Encodable<Json> for str {
  type Value = StringMarker;
  type Single = StringMarker;
  type Element = StringMarker;
  const STREAM_ELEMENT: Option<()> = None;
}
macro_rules! json_leaf {
  ($l:lifetime, $ty:ty, $m:ty, $ref:ty, |$r:ident| $read:expr) => {
    impl Encodable<Json> for $ty {
      type Value = $m;
      type Single = $m;
      type Element = $m;
      const STREAM_ELEMENT: Option<()> = None;
    }
    impl Shape<Json> for $ty {
      type Ref<$l> = $ref;
      type PartialRef<$l> = $ref;
      type PartialRefValue<$l> = $ref;
      vec_lists!();
      lazy_values!(Json);
      fn check_form(
        $r: &mut Reader<'_>,
        _: Place,
        _: &mut DecodeCx<'_, Json>,
      ) -> Result<(), DecodeError> {
        $read.map(|_| ())
      }
      fn absent_ref<$l>() -> Option<$ref>
      where
        Self: $l,
      {
        None
      }
      fn absent_partial_ref<$l>() -> Option<$ref>
      where
        Self: $l,
      {
        None
      }
      fn decode_ref<$l>(
        $r: &mut Reader<$l>,
        _: &mut DecodeCx<'_, Json>,
      ) -> Result<$ref, DecodeError>
      where
        Self: $l,
      {
        $read
      }
      fn decode_ref_element<$l>(
        $r: &mut Reader<$l>,
        _: &mut DecodeCx<'_, Json>,
      ) -> Result<$ref, DecodeError>
      where
        Self: $l,
      {
        $read
      }
      fn decode_partial_ref<$l>(
        $r: &mut Reader<$l>,
        _: &bool,
        _: &mut DecodeCx<'_, Json>,
      ) -> Result<$ref, DecodeError>
      where
        Self: $l,
      {
        $read
      }
      fn decode_partial_ref_single<$l>(
        $r: &mut Reader<$l>,
        _: &bool,
        _: &mut DecodeCx<'_, Json>,
      ) -> Result<$ref, DecodeError>
      where
        Self: $l,
      {
        $read
      }
      fn decode_partial_ref_element<$l>(
        $r: &mut Reader<$l>,
        _: &bool,
        _: &mut DecodeCx<'_, Json>,
      ) -> Result<$ref, DecodeError>
      where
        Self: $l,
      {
        $read
      }
    }
  };
}
json_leaf!('a, String, StringMarker, JsonStr<'a>, |r| r.raw_str().map(JsonStr));
