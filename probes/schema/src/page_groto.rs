//! What the generator writes for `Page<T>` under the binary flavor.
use crate::{NonNull, Scope, page::*};
use core::marker::PhantomData;
use traits::{grost::*, groto::*, groto_lazy::*, vec_lists};

type Val<T> = <T as Shape<Groto>>::Value;
type Sing<T> = <T as Shape<Groto>>::Single;
type Elem<T> = <T as Shape<Groto>>::Element;
type Items<T> = ListMarker<Elem<T>>;
type Obj<T> = ObjectMarker<Page<T>>;
type Sel<T> = PageSelector<<T as Selectable>::Selector>;

/// The one classifier: the decode loops, the check, the rescan and `unknown_fields` all ask it. A
/// generic message matches the tag and then compares the wire type, because a pattern cannot hold a
/// constant that depends on `T`.
fn field_of<T: Shape<Groto>>(key: Key) -> Option<(PageIndex, Form)> {
  let value = |f: PageIndex| value_form::<T>(key).map(|form| (f, form));
  let list = |f: PageIndex| list_form::<Sing<T>>(key).map(|form| (f, form));
  match key.tag {
    1 => list(PageIndex::Items),
    2 => value(PageIndex::Maybe),
    3 => value(PageIndex::First),
    4 => list(PageIndex::Feed),
    _ => None,
  }
}

/// What a shape holds, by reference. `None`: a partial shape without that field.
struct Parts<'f, I, V, N> {
  items: Option<&'f I>,
  maybe: Option<&'f V>,
  first: Option<&'f N>,
  feed: Option<&'f I>,
}
/// The one encode. `maybe` is written under `VM`: `Single` in a full shape, where it can be a null,
/// and `Value` in a partial one. `E` is what the two lists hold, and `feed` writes it one record at
/// a time.
fn encode_fields<T, VM, E, I, V, N>(
  p: Parts<'_, I, V, N>,
  sel: Option<&Sel<T>>,
  b: &mut Vec<u8>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  T: Shape<Groto>,
  VM: Wire<Groto, Selector = <T as Selectable>::Selector>,
  E: PartialEncode<Groto, Sing<T>>,
  I: PartialEncode<Groto, Items<T>> + EachRef<E>,
  V: PartialEncode<Groto, VM>,
  N: PartialEncode<Groto, Val<T>>,
{
  let Some(s) = sel else {
    put_field::<Items<T>, I>(b, 1, p.items, &Whole, cx)?;
    put_field::<VM, V>(b, 2, p.maybe, &Whole, cx)?;
    put_field::<Val<T>, N>(b, 3, p.first, &Whole, cx)?;
    return put_stream::<Sing<T>, E, I>(b, 4, p.feed, &Whole, cx);
  };
  put_field::<Items<T>, I>(
    b,
    1,
    p.items.filter(|_| !s.items.is_none()),
    &Select(&s.items),
    cx,
  )?;
  put_field::<VM, V>(
    b,
    2,
    p.maybe.filter(|_| !s.maybe.is_none()),
    &Select(&s.maybe),
    cx,
  )?;
  put_field::<Val<T>, N>(
    b,
    3,
    p.first.filter(|_| !s.first.is_none()),
    &Select(&s.first),
    cx,
  )?;
  put_stream::<Sing<T>, E, I>(
    b,
    4,
    p.feed.filter(|_| !s.feed.is_none()),
    &Select(&s.feed),
    cx,
  )
}
fn forward_fields<T, VM, E, I, V, N>(
  p: Parts<'_, I, V, N>,
  b: &mut Vec<u8>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  T: Shape<Groto>,
  VM: Wire<Groto>,
  E: Forward<Groto, Sing<T>>,
  I: Forward<Groto, Items<T>> + EachRef<E>,
  V: Forward<Groto, VM>,
  N: Forward<Groto, Val<T>>,
{
  put_field::<Items<T>, I>(b, 1, p.items, &Forwarded, cx)?;
  put_field::<VM, V>(b, 2, p.maybe, &Forwarded, cx)?;
  put_field::<Val<T>, N>(b, 3, p.first, &Forwarded, cx)?;
  put_stream::<Sing<T>, E, I>(b, 4, p.feed, &Forwarded, cx)
}
fn put_body(out: &mut Out<'_>, body: &[u8]) {
  put_varint(out.buf, body.len() as u64);
  out.buf.extend_from_slice(body)
}

/// The value codec of each shape: its own length, then the body.
macro_rules! shape_encode { ([$($g:tt)*] $ty:ty, $vm:ty, $e:ty, |$s:ident| $parts:expr) => {
  impl<$($g)*> $ty {
    pub fn body(&self, sel: Option<&Sel<T>>, ctx: &Context) -> Result<Vec<u8>, EncodeError> {
      let $s = self;
      let mut b = Vec::new();
      encode_fields::<T, $vm, $e, _, _, _>($parts, sel, &mut b, &mut WriteCx { ctx })?;
      Ok(b)
    }
  }
  impl<$($g)*> Encode<Groto, Obj<T>> for $ty {
    fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize { let n = self.body(None, cx.ctx).map_or(0, |b| b.len()); varint_len(n as u64) + n }
    fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> { put_body(out, &self.body(None, cx.ctx)?); Ok(()) }
  }
  impl<$($g)*> PartialEncode<Groto, Obj<T>> for $ty {
    fn partial_encoded_len(&self, sel: &Sel<T>, cx: &mut SizeCx<'_, Groto>) -> usize { let n = self.body(Some(sel), cx.ctx).map_or(0, |b| b.len()); varint_len(n as u64) + n }
    fn partial_encode(&self, sel: &Sel<T>, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> { put_body(out, &self.body(Some(sel), cx.ctx)?); Ok(()) }
  }
} }
shape_encode!([T: Param<Scope, Groto>] Page<T>, Sing<T>, T,
  |s| Parts { items: Some(&s.items), maybe: Some(&s.maybe), first: Some(&s.first), feed: Some(&s.feed) });
shape_encode!([T: Param<Scope, Groto>] PartialPage<T>, Val<T>, <T as Selectable>::Partial,
  |s| Parts { items: s.items.as_ref(), maybe: s.maybe.as_ref(), first: s.first.as_ref(), feed: s.feed.as_ref() });
shape_encode!(['a, T: Param<Scope, Groto> + 'a] PageRef<'a, T>, Sing<T>, <T as Shape<Groto>>::Ref<'a>, |s| s.parts());
shape_encode!(['a, T: Param<Scope, Groto> + 'a] PartialPageRef<'a, T>, Val<T>, <T as Shape<Groto>>::PartialRef<'a>, |s| s.parts());

// --- the owned decoders
impl<'de, T: Param<Scope, Groto>> Decode<'de, Groto, Obj<T>> for Page<T> {
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let mut b = r.sub()?;
    let (mut items, mut feed) = (Fill::<Vec<T>>::default(), Fill::<Vec<T>>::default());
    let (mut maybe, mut first) = (None, None);
    loop {
      let start = b.pos();
      let Some(key) = b.key()? else { break };
      match field_of::<T>(key) {
        Some((PageIndex::Maybe, form)) => {
          one_value(form)?;
          maybe = Some(<T as Decode<'de, Groto, Sing<T>>>::decode(&mut b, cx)?)
        }
        Some((PageIndex::First, form)) => {
          one_value(form)?;
          first = Some(<NonNull<T> as Decode<'de, Groto, Val<T>>>::decode(
            &mut b, cx,
          )?)
        }
        Some((f, form)) => {
          let fill = if f == PageIndex::Items {
            &mut items
          } else {
            &mut feed
          };
          fill.record::<Elem<T>, T>(
            (form, start, key.tag),
            &mut b,
            cx,
            |r, cx| <Vec<T> as Decode<'de, Groto, Items<T>>>::decode(r, cx),
            |r, cx| <T as Decode<'de, Groto, Sing<T>>>::decode(r, cx),
            || <T as Selectable>::absent(),
          )?
        }
        None => b.skip(key)?,
      }
    }
    Ok(Page {
      items: items.list.ok_or("Page.items")?,
      maybe: match maybe {
        Some(v) => v,
        None => <T as Selectable>::absent().ok_or("Page.maybe")?,
      },
      first: first.ok_or("Page.first")?,
      feed: feed.list.ok_or("Page.feed")?,
    })
  }
}
impl<'de, T: Param<Scope, Groto>> PartialDecode<'de, Groto, Obj<T>> for PartialPage<T> {
  fn partial_decode(
    r: &mut Reader<'de>,
    sel: &Sel<T>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    type Part<T> = <T as Selectable>::Partial;
    type PartValue<T> = <T as Selectable>::PartialValue;
    let mut b = r.sub()?;
    let (mut items, mut feed) = (
      Fill::<Vec<Part<T>>>::default(),
      Fill::<Vec<Part<T>>>::default(),
    );
    let (mut maybe, mut first) = (None, None);
    loop {
      let start = b.pos();
      let Some(key) = b.key()? else { break };
      match field_of::<T>(key).filter(|(f, _)| sel.contains(*f)) {
        Some((PageIndex::Maybe, form)) => {
          one_value(form)?;
          maybe = Some(
            <PartValue<T> as PartialDecode<'de, Groto, Val<T>>>::partial_decode(
              &mut b, &sel.maybe, cx,
            )?,
          )
        }
        Some((PageIndex::First, form)) => {
          one_value(form)?;
          first = Some(
            <PartValue<T> as PartialDecode<'de, Groto, Val<T>>>::partial_decode(
              &mut b, &sel.first, cx,
            )?,
          )
        }
        Some((f, form)) => {
          let fill = if f == PageIndex::Items {
            &mut items
          } else {
            &mut feed
          };
          fill.record::<Elem<T>, Part<T>>(
            (form, start, key.tag),
            &mut b,
            cx,
            |r, cx| {
              <Vec<Part<T>> as PartialDecode<'de, Groto, Items<T>>>::partial_decode(
                r,
                sel.of(f),
                cx,
              )
            },
            |r, cx| {
              <Part<T> as PartialDecode<'de, Groto, Sing<T>>>::partial_decode(r, sel.of(f), cx)
            },
            || <Part<T> as PartialDecode<'de, Groto, Sing<T>>>::null(),
          )?
        }
        None => b.skip(key)?,
      }
    }
    Ok(PartialPage {
      items: items.list,
      maybe,
      first,
      feed: feed.list,
    })
  }
}

// --- the eager borrowed shapes
/// What a borrowed message keeps so that forwarding loses nothing.
#[derive(Clone, Copy, Debug)]
pub struct Meta<'a> {
  source: &'a [u8],
  unknown: u32,
  unselected: bool,
  dirty: bool,
}

/// `items` and `feed` have one type, though one is packed and the other a stream.
pub struct PageRef<'a, T: Param<Scope, Groto> + 'a> {
  items: <T as Shape<Groto>>::ListRef<'a>,
  maybe: <T as Shape<Groto>>::Ref<'a>,
  first: <NonNull<T> as Shape<Groto>>::Ref<'a>,
  feed: <T as Shape<Groto>>::ListRef<'a>,
  meta: Meta<'a>,
}
pub struct PartialPageRef<'a, T: Param<Scope, Groto> + 'a> {
  items: Option<<T as Shape<Groto>>::PartialListRef<'a>>,
  maybe: Option<<T as Shape<Groto>>::PartialRefValue<'a>>,
  first: Option<<T as Shape<Groto>>::PartialRefValue<'a>>,
  feed: Option<<T as Shape<Groto>>::PartialListRef<'a>>,
  /// The fields this shape holds, one bit each: a record of any other field is copied on forward.
  held: u8,
  meta: Meta<'a>,
}
const fn bit(f: PageIndex) -> u8 {
  1 << (f as u8)
}
const FIELDS: [PageIndex; 4] = [
  PageIndex::Items,
  PageIndex::Maybe,
  PageIndex::First,
  PageIndex::Feed,
];

/// Fields are private: every write goes through a setter, and `*_mut` marks the message as it
/// lends.
impl<'a, T: Param<Scope, Groto> + 'a> PageRef<'a, T> {
  pub fn items(&self) -> &<T as Shape<Groto>>::ListRef<'a> {
    &self.items
  }
  pub fn feed(&self) -> &<T as Shape<Groto>>::ListRef<'a> {
    &self.feed
  }
  pub fn maybe_mut(&mut self) -> &mut <T as Shape<Groto>>::Ref<'a> {
    self.meta.dirty = true;
    &mut self.maybe
  }
  pub fn set_first(&mut self, v: <NonNull<T> as Shape<Groto>>::Ref<'a>) {
    self.meta.dirty = true;
    self.first = v
  }
  pub fn unknown_fields(&self) -> Vec<&'a [u8]> {
    if self.meta.unknown == 0 {
      Vec::new()
    } else {
      undecoded::<T>(self.meta.source, |f| f.is_none())
    }
  }
  fn parts(
    &self,
  ) -> Parts<
    '_,
    <T as Shape<Groto>>::ListRef<'a>,
    <T as Shape<Groto>>::Ref<'a>,
    <NonNull<T> as Shape<Groto>>::Ref<'a>,
  > {
    Parts {
      items: Some(&self.items),
      maybe: Some(&self.maybe),
      first: Some(&self.first),
      feed: Some(&self.feed),
    }
  }
}
impl<'a, T: Param<Scope, Groto> + 'a> PartialPageRef<'a, T> {
  pub fn set_maybe(&mut self, v: Option<<T as Shape<Groto>>::PartialRefValue<'a>>) {
    self.meta.dirty = true;
    self.held |= bit(PageIndex::Maybe);
    self.maybe = v;
  }
  fn parts(
    &self,
  ) -> Parts<
    '_,
    <T as Shape<Groto>>::PartialListRef<'a>,
    <T as Shape<Groto>>::PartialRefValue<'a>,
    <T as Shape<Groto>>::PartialRefValue<'a>,
  > {
    Parts {
      items: self.items.as_ref(),
      maybe: self.maybe.as_ref(),
      first: self.first.as_ref(),
      feed: self.feed.as_ref(),
    }
  }
}
/// The records of one level that `pick` names, in source order. Only called where a record is known
/// to be there. A `Reader` error cannot occur: the framing was checked at decode.
fn undecoded<'a, T: Shape<Groto>>(
  source: &'a [u8],
  pick: impl Fn(Option<PageIndex>) -> bool,
) -> Vec<&'a [u8]> {
  let (mut r, mut out) = (Reader::new(source), Vec::new());
  loop {
    let start = r.pos();
    let Ok(Some(key)) = r.key() else { return out };
    if r.skip(key).is_err() {
      return out;
    }
    if pick(field_of::<T>(key).map(|(f, _)| f)) {
      out.push(r.since(start))
    }
  }
}
/// `Block`: a record of a field that was not selected is read by its own type before it is sent on.
/// The duplicate policy does not look at it, because it covers decoded fields.
fn check_unselected<T: Param<Scope, Groto>>(
  meta: &Meta<'_>,
  held: u8,
  ctx: &Context,
) -> Result<(), EncodeError> {
  if !meta.unselected {
    return Ok(());
  }
  let (mut r, mut cx) = (
    Reader::new(meta.source),
    DecodeCx::<Groto> {
      ctx,
      budget: usize::MAX,
    },
  );
  while let Some(key) = r.key()? {
    match field_of::<T>(key).filter(|(f, _)| held & bit(*f) == 0) {
      None => r.skip(key)?,
      Some((PageIndex::Maybe | PageIndex::First, form)) => {
        one_value(form)?;
        <T as Shape<Groto>>::decode_ref(&mut r, &mut cx)?;
      }
      Some((_, Form::Packed)) => {
        <Vec<T> as Shape<Groto>>::decode_ref(&mut r, &mut cx)?;
      }
      Some((_, Form::NullElement)) => {
        r.sub()?.end()?;
        <T as Shape<Groto>>::absent_ref().ok_or("null element")?;
      }
      Some((_, Form::Value | Form::Element)) => {
        <T as Shape<Groto>>::decode_ref(&mut r, &mut cx)?;
      }
    }
  }
  Ok(())
}

impl<'a, T: Param<Scope, Groto> + 'a> Forward<Groto, Obj<T>> for PageRef<'a, T> {
  fn forward_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    let mut b = Vec::new();
    let _ = <Self as Forward<Groto, Obj<T>>>::forward(
      self,
      &mut Out { buf: &mut b },
      &mut WriteCx { ctx: cx.ctx },
    );
    b.len()
  }
  fn forward(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    if !self.meta.dirty {
      put_body(out, self.meta.source);
      return Ok(());
    } // one memcpy, no scan
    let mut b = Vec::new();
    forward_fields::<T, Sing<T>, <T as Shape<Groto>>::Ref<'a>, _, _, _>(self.parts(), &mut b, cx)?;
    for raw in self.unknown_fields() {
      b.extend_from_slice(raw)
    }
    put_body(out, &b);
    Ok(())
  }
}
impl<'a, T: Param<Scope, Groto> + 'a> Forward<Groto, Obj<T>> for PartialPageRef<'a, T> {
  fn check(&self, ctx: &Context) -> Result<(), EncodeError> {
    check_unselected::<T>(&self.meta, self.held, ctx)?;
    // grost asks one bit first, "something below was not selected", and walks only then
    for v in [&self.items, &self.feed].into_iter().flatten() {
      <<T as Shape<Groto>>::PartialListRef<'a> as Forward<Groto, Items<T>>>::check(v, ctx)?
    }
    for v in [&self.maybe, &self.first].into_iter().flatten() {
      <<T as Shape<Groto>>::PartialRefValue<'a> as Forward<Groto, Val<T>>>::check(v, ctx)?
    }
    Ok(())
  }
  fn forward_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    let mut b = Vec::new();
    let _ = <Self as Forward<Groto, Obj<T>>>::forward(
      self,
      &mut Out { buf: &mut b },
      &mut WriteCx { ctx: cx.ctx },
    );
    b.len()
  }
  fn forward(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    if !self.meta.dirty {
      put_body(out, self.meta.source);
      return Ok(());
    }
    let mut b = Vec::new();
    forward_fields::<T, Val<T>, <T as Shape<Groto>>::PartialRef<'a>, _, _, _>(
      self.parts(),
      &mut b,
      cx,
    )?;
    if self.meta.unselected || self.meta.unknown > 0 {
      for raw in undecoded::<T>(self.meta.source, |f| {
        f.is_none_or(|f| self.held & bit(f) == 0)
      }) {
        b.extend_from_slice(raw)
      }
    }
    put_body(out, &b);
    Ok(())
  }
}
impl<'a, T: Param<Scope, Groto> + 'a> IntoOwnedShape<Groto, Page<T>> for PageRef<'a, T> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Page<T>, DecodeError> {
    Ok(Page {
      items: <<T as Shape<Groto>>::ListRef<'a> as IntoOwnedShape<Groto, Vec<T>>>::to_owned_shape(&self.items, cx)?,
      maybe: <<T as Shape<Groto>>::Ref<'a> as IntoOwnedShape<Groto, T>>::to_owned_shape(&self.maybe, cx)?,
      first: <<NonNull<T> as Shape<Groto>>::Ref<'a> as IntoOwnedShape<Groto, NonNull<T>>>::to_owned_shape(&self.first, cx)?,
      feed: <<T as Shape<Groto>>::ListRef<'a> as IntoOwnedShape<Groto, Vec<T>>>::to_owned_shape(&self.feed, cx)?,
    })
  }
}
impl<'a, T: Param<Scope, Groto> + 'a> IntoOwnedShape<Groto, PartialPage<T>>
  for PartialPageRef<'a, T>
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<PartialPage<T>, DecodeError> {
    type Pv<T> = <T as Selectable>::PartialValue;
    type Pl<T> = Vec<<T as Selectable>::Partial>;
    let list = |v: &Option<<T as Shape<Groto>>::PartialListRef<'a>>,
                cx: &mut DecodeCx<'_, Groto>| {
      v.as_ref()
        .map(|v| {
          <<T as Shape<Groto>>::PartialListRef<'a> as IntoOwnedShape<Groto, Pl<T>>>::to_owned_shape(
            v, cx,
          )
        })
        .transpose()
    };
    let value = |v: &Option<<T as Shape<Groto>>::PartialRefValue<'a>>,
                 cx: &mut DecodeCx<'_, Groto>| {
      v.as_ref().map(|v| <<T as Shape<Groto>>::PartialRefValue<'a> as IntoOwnedShape<Groto, Pv<T>>>::to_owned_shape(v, cx)).transpose()
    };
    Ok(PartialPage {
      items: list(&self.items, cx)?,
      maybe: value(&self.maybe, cx)?,
      first: value(&self.first, cx)?,
      feed: list(&self.feed, cx)?,
    })
  }
}
impl<'a, T: Param<Scope, Groto> + 'a> Keep<Sel<T>> for PartialPageRef<'a, T> {
  /// One bit cannot say which fields were edited, and the source still has their old values. So an
  /// edited message refuses before anything changes.
  fn keep(&mut self, sel: &Sel<T>) -> Result<(), Edited> {
    if self.meta.dirty {
      return Err(Edited);
    }
    keep_field(&mut self.items, &sel.items)?;
    keep_field(&mut self.maybe, &sel.maybe)?;
    keep_field(&mut self.first, &sel.first)?;
    keep_field(&mut self.feed, &sel.feed)?;
    let kept = FIELDS
      .into_iter()
      .filter(|f| sel.contains(*f))
      .fold(0, |b, f| b | bit(f));
    self.meta.unselected |= self.held & !kept != 0; // the source still holds what the shape let go
    self.held &= kept;
    Ok(())
  }
}

// --- the lazy shapes: a handle on the body
/// Where a field stands in the body: a value, a packed list, or the stretch from a stream's first
/// record to its last. A field seen twice is remembered as such, and its accessor says so: a lazy
/// shape applies the duplicate policy on access.
#[derive(Clone, Copy)]
struct At {
  found: Found,
  start: usize,
  end: usize,
}
#[derive(Clone, Copy)]
enum Found {
  Value,
  Packed,
  /// Elements behind identifiers of their own, and the form of the first.
  Stream(Form),
  Twice,
}
type Places = [Option<At>; 4];
fn places<T: Shape<Groto>>(body: &[u8]) -> Result<Places, DecodeError> {
  let mut places: Places = [None; 4];
  let mut r = Reader::new(body);
  loop {
    let record = r.pos();
    let Some(key) = r.key()? else {
      return Ok(places);
    };
    let value = r.pos();
    r.skip(key)?;
    let Some((f, form)) = field_of::<T>(key) else {
      continue;
    };
    let place = &mut places[f as usize - 1];
    let (found, start) = match (*place, form) {
      (None, Form::Value) => (Found::Value, value),
      (None, Form::Packed) => (Found::Packed, value),
      (None, Form::Element | Form::NullElement) => (Found::Stream(form), record),
      (
        Some(At {
          found: Found::Stream(first),
          start,
          ..
        }),
        Form::Element | Form::NullElement,
      ) => (Found::Stream(first), start),
      (Some(_), _) => (Found::Twice, record),
    };
    *place = Some(At {
      found,
      start,
      end: r.pos(),
    });
  }
}
fn value_at<RB: Chunk>(body: &RB, at: Option<At>) -> Result<Option<RB>, DecodeError> {
  let Some(At { found, start, end }) = at else {
    return Ok(None);
  };
  match found {
    Found::Value => Ok(Some(body.segment(start..end))),
    // A field that holds one value takes no element.
    Found::Stream(first) => Err(one_value(first).err().unwrap_or("duplicate field")),
    Found::Packed | Found::Twice => Err("duplicate field"),
  }
}
fn list_at<RB: Chunk>(
  body: &RB,
  at: Option<At>,
  tag: u32,
) -> Result<Option<ListAt<RB>>, DecodeError> {
  let Some(At { found, start, end }) = at else {
    return Ok(None);
  };
  let bytes = body.segment(start..end);
  match found {
    Found::Packed => Ok(Some(ListAt::Packed(bytes))),
    Found::Stream(_) => Ok(Some(ListAt::Stream {
      stretch: bytes,
      tag,
    })),
    Found::Value | Found::Twice => Err("duplicate field"),
  }
}
pub struct LazyPageRef<RB, T> {
  body: RB,
  at: Places,
  ctx: Context,
  budget: usize,
  _t: PhantomData<fn() -> T>,
}
pub struct LazyPartialPageRef<RB, T: Selectable> {
  body: RB,
  at: Places,
  sel: PageSelector<T::Selector>,
  ctx: Context,
  budget: usize,
  _t: PhantomData<fn() -> T>,
}
impl<RB: Chunk, T: Param<Scope, Groto>> LazyPageRef<RB, T> {
  fn new(body: RB, cx: &DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let at = places::<T>(body.buffer())?;
    Ok(Self {
      body,
      at,
      ctx: cx.ctx.clone(),
      budget: cx.budget,
      _t: PhantomData,
    })
  }
  /// `None`: the field is missing.
  pub fn maybe(&self) -> Result<Option<<T as Shape<Groto>>::Lazy<RB>>, DecodeError> {
    let Some(bytes) = value_at(&self.body, self.at[1])? else {
      return Ok(None);
    };
    <T as Shape<Groto>>::lazy(
      bytes,
      Place::Single,
      &DecodeCx {
        ctx: &self.ctx,
        budget: self.budget,
      },
    )
    .map(Some)
  }
  pub fn items(&self) -> Result<LazyList<RB, T>, DecodeError> {
    self.list(PageIndex::Items)
  }
  pub fn feed(&self) -> Result<LazyList<RB, T>, DecodeError> {
    self.list(PageIndex::Feed)
  }
  fn list(&self, f: PageIndex) -> Result<LazyList<RB, T>, DecodeError> {
    let at = list_at(&self.body, self.at[f as usize - 1], f as u32)?.ok_or("a missing list")?;
    Ok(LazyList::new(at, &self.ctx, self.budget))
  }
}
impl<RB: Chunk, T: Param<Scope, Groto>> LazyPartialPageRef<RB, T> {
  fn new(body: RB, sel: Sel<T>, cx: &DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let at = places::<T>(body.buffer())?;
    Ok(Self {
      body,
      at,
      sel,
      ctx: cx.ctx.clone(),
      budget: cx.budget,
      _t: PhantomData,
    })
  }
  /// `None`: the field is missing, or was not selected.
  pub fn maybe(&self) -> Result<Option<<T as Shape<Groto>>::LazyPartial<RB>>, DecodeError> {
    if self.sel.maybe.is_none() {
      return Ok(None);
    }
    let Some(bytes) = value_at(&self.body, self.at[1])? else {
      return Ok(None);
    };
    <T as Shape<Groto>>::lazy_partial(
      bytes,
      Place::Single,
      self.sel.maybe.clone(),
      &DecodeCx {
        ctx: &self.ctx,
        budget: self.budget,
      },
    )
    .map(Some)
  }
  pub fn items(&self) -> Result<Option<LazyPartialList<RB, T>>, DecodeError> {
    self.list(PageIndex::Items)
  }
  pub fn feed(&self) -> Result<Option<LazyPartialList<RB, T>>, DecodeError> {
    self.list(PageIndex::Feed)
  }
  fn list(&self, f: PageIndex) -> Result<Option<LazyPartialList<RB, T>>, DecodeError> {
    if !self.sel.contains(f) {
      return Ok(None);
    }
    let at = list_at(&self.body, self.at[f as usize - 1], f as u32)?;
    Ok(at.map(|at| LazyPartialList::new(at, self.sel.of(f).clone(), &self.ctx, self.budget)))
  }
}
impl<RB: Chunk, T: Param<Scope, Groto>> LazyShape<Groto, Page<T>> for LazyPageRef<RB, T> {
  fn validate(&mut self, cx: &mut DecodeCx<'_, Groto>) -> Result<(), DecodeError> {
    read_ref::<T>(Reader::new(self.body.buffer()), cx).map(|_| ())
  }
  fn to_eager<'a>(&'a self, cx: &mut DecodeCx<'_, Groto>) -> Result<PageRef<'a, T>, DecodeError>
  where
    Page<T>: 'a,
  {
    read_ref::<T>(Reader::new(self.body.buffer()), cx)
  }
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Page<T>, DecodeError> {
    let r = read_ref::<T>(Reader::new(self.body.buffer()), cx)?;
    <PageRef<'_, T> as IntoOwnedShape<Groto, Page<T>>>::to_owned_shape(&r, cx)
  }
}
impl<RB: Chunk, T: Param<Scope, Groto>> LazyPartialShape<Groto, Page<T>>
  for LazyPartialPageRef<RB, T>
{
  fn validate(&mut self, cx: &mut DecodeCx<'_, Groto>) -> Result<(), DecodeError> {
    read_partial_ref::<T>(Reader::new(self.body.buffer()), &self.sel, cx).map(|_| ())
  }
  fn to_eager<'a>(
    &'a self,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PartialPageRef<'a, T>, DecodeError>
  where
    Page<T>: 'a,
  {
    read_partial_ref::<T>(Reader::new(self.body.buffer()), &self.sel, cx)
  }
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<PartialPage<T>, DecodeError> {
    let r = read_partial_ref::<T>(Reader::new(self.body.buffer()), &self.sel, cx)?;
    <PartialPageRef<'_, T> as IntoOwnedShape<Groto, PartialPage<T>>>::to_owned_shape(&r, cx)
  }
}

// --- the borrowed decoders, and the family
fn read_ref<'a, T: Param<Scope, Groto> + 'a>(
  mut b: Reader<'a>,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<PageRef<'a, T>, DecodeError> {
  let (mut items, mut feed) = (
    Fill::<<T as Shape<Groto>>::ListRef<'a>>::default(),
    Fill::<<T as Shape<Groto>>::ListRef<'a>>::default(),
  );
  let (mut maybe, mut first, mut unknown) = (None, None, 0);
  loop {
    let start = b.pos();
    let Some(key) = b.key()? else { break };
    match field_of::<T>(key) {
      Some((PageIndex::Maybe, form)) => {
        one_value(form)?;
        maybe = Some(<T as Shape<Groto>>::decode_ref(&mut b, cx)?)
      }
      Some((PageIndex::First, form)) => {
        one_value(form)?;
        first = Some(<NonNull<T> as Shape<Groto>>::decode_ref(&mut b, cx)?)
      }
      Some((f, form)) => {
        let fill = if f == PageIndex::Items {
          &mut items
        } else {
          &mut feed
        };
        fill.record::<Elem<T>, <T as Shape<Groto>>::Ref<'a>>(
          (form, start, key.tag),
          &mut b,
          cx,
          |r, cx| <Vec<T> as Shape<Groto>>::decode_ref(r, cx),
          |r, cx| <T as Shape<Groto>>::decode_ref(r, cx),
          || <T as Shape<Groto>>::absent_ref(),
        )?
      }
      None => {
        b.skip(key)?;
        unknown += 1
      }
    }
  }
  Ok(PageRef {
    items: items.list.ok_or("Page.items")?,
    maybe: match maybe {
      Some(v) => v,
      None => <T as Shape<Groto>>::absent_ref().ok_or("Page.maybe")?,
    },
    first: first.ok_or("Page.first")?,
    feed: feed.list.ok_or("Page.feed")?,
    meta: Meta {
      source: b.since(0),
      unknown,
      unselected: false,
      dirty: false,
    },
  })
}
fn read_partial_ref<'a, T: Param<Scope, Groto> + 'a>(
  mut b: Reader<'a>,
  sel: &Sel<T>,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<PartialPageRef<'a, T>, DecodeError> {
  let (mut items, mut feed) = (
    Fill::<<T as Shape<Groto>>::PartialListRef<'a>>::default(),
    Fill::<<T as Shape<Groto>>::PartialListRef<'a>>::default(),
  );
  let (mut maybe, mut first, mut unknown, mut unselected) = (None, None, 0, false);
  loop {
    let start = b.pos();
    let Some(key) = b.key()? else { break };
    let field = field_of::<T>(key);
    match field.filter(|(f, _)| sel.contains(*f)) {
      Some((PageIndex::Maybe, form)) => {
        one_value(form)?;
        maybe = Some(<T as Shape<Groto>>::decode_partial_ref(
          &mut b, &sel.maybe, cx,
        )?)
      }
      Some((PageIndex::First, form)) => {
        one_value(form)?;
        first = Some(<T as Shape<Groto>>::decode_partial_ref(
          &mut b, &sel.first, cx,
        )?)
      }
      Some((f, form)) => {
        let fill = if f == PageIndex::Items {
          &mut items
        } else {
          &mut feed
        };
        fill.record::<Elem<T>, <T as Shape<Groto>>::PartialRef<'a>>(
          (form, start, key.tag),
          &mut b,
          cx,
          |r, cx| <Vec<T> as Shape<Groto>>::decode_partial_ref(r, sel.of(f), cx),
          |r, cx| <T as Shape<Groto>>::decode_partial_ref_single(r, sel.of(f), cx),
          || <T as Shape<Groto>>::absent_partial_ref(),
        )?
      }
      None => {
        b.skip(key)?;
        if field.is_some() {
          unselected = true
        } else {
          unknown += 1
        }
      }
    }
  }
  let held = FIELDS
    .into_iter()
    .filter(|f| sel.contains(*f))
    .fold(0, |b, f| b | bit(f));
  Ok(PartialPageRef {
    items: items.list,
    maybe,
    first,
    feed: feed.list,
    held,
    meta: Meta {
      source: b.since(0),
      unknown,
      unselected,
      dirty: false,
    },
  })
}
impl<T: Param<Scope, Groto>> Shape<Groto> for Page<T> {
  type Value = Obj<T>;
  type Single = Obj<T>;
  type Element = Obj<T>;
  const STREAM_ELEMENT: Option<WireType> = None;
  type Ref<'a>
    = PageRef<'a, T>
  where
    Self: 'a;
  type PartialRef<'a>
    = PartialPageRef<'a, T>
  where
    Self: 'a;
  type PartialRefValue<'a>
    = PartialPageRef<'a, T>
  where
    Self: 'a;
  vec_lists!();
  type Lazy<RB: Chunk> = LazyPageRef<RB, T>;
  type LazyPartial<RB: Chunk> = LazyPartialPageRef<RB, T>;
  fn absent_ref<'a>() -> Option<PageRef<'a, T>>
  where
    Self: 'a,
  {
    None
  }
  fn absent_partial_ref<'a>() -> Option<PartialPageRef<'a, T>>
  where
    Self: 'a,
  {
    None
  }
  fn decode_ref<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PageRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_ref::<T>(r.sub()?, cx)
  }
  fn decode_ref_element<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PageRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_ref::<T>(r.sub()?, cx)
  }
  fn decode_partial_ref<'a>(
    r: &mut Reader<'a>,
    sel: &Sel<T>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PartialPageRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_partial_ref::<T>(r.sub()?, sel, cx)
  }
  fn decode_partial_ref_single<'a>(
    r: &mut Reader<'a>,
    sel: &Sel<T>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PartialPageRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_partial_ref::<T>(r.sub()?, sel, cx)
  }
  fn decode_partial_ref_element<'a>(
    r: &mut Reader<'a>,
    sel: &Sel<T>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PartialPageRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_partial_ref::<T>(r.sub()?, sel, cx)
  }
  /// `bytes` is the value, its length prefix included, and is the same in every place. The handle
  /// keeps the body alone.
  fn lazy<RB: Chunk>(
    bytes: RB,
    _: Place,
    cx: &DecodeCx<'_, Groto>,
  ) -> Result<LazyPageRef<RB, T>, DecodeError> {
    LazyPageRef::new(body_of(bytes), cx)
  }
  fn lazy_partial<RB: Chunk>(
    bytes: RB,
    _: Place,
    sel: Sel<T>,
    cx: &DecodeCx<'_, Groto>,
  ) -> Result<LazyPartialPageRef<RB, T>, DecodeError> {
    LazyPartialPageRef::new(body_of(bytes), sel, cx)
  }
}
fn body_of<RB: Chunk>(bytes: RB) -> RB {
  let mut r = Reader::new(bytes.buffer());
  let head = r.varint32().map_or(0, |_| r.pos());
  let end = bytes.buffer().len();
  bytes.segment(head..end)
}
pub fn decode<'a, T: Param<Scope, Groto> + 'a>(
  body: &'a [u8],
  ctx: &Context,
) -> Result<PageRef<'a, T>, DecodeError> {
  read_ref::<T>(
    Reader::new(body),
    &mut DecodeCx {
      ctx,
      budget: 1 << 20,
    },
  )
}
pub fn partial_decode<'a, T: Param<Scope, Groto> + 'a>(
  body: &'a [u8],
  sel: &Sel<T>,
  ctx: &Context,
) -> Result<PartialPageRef<'a, T>, DecodeError> {
  read_partial_ref::<T>(
    Reader::new(body),
    sel,
    &mut DecodeCx {
      ctx,
      budget: 1 << 20,
    },
  )
}
/// The entry point: check once, then write. The two passes check nothing again.
pub fn forward<S: Forward<Groto, M>, M: Wire<Groto>>(
  shape: &S,
  ctx: &Context,
) -> Result<Vec<u8>, EncodeError> {
  if !ctx.pass_unvalidated {
    shape.check(ctx)?
  }
  let mut b = Vec::new();
  shape.forward(&mut Out { buf: &mut b }, &mut WriteCx { ctx })?;
  Ok(b)
}
