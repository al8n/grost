//! What the generator writes for `Page<T>` under the binary flavor.
use crate::{NonNull, Scope, page::*};
use core::{marker::PhantomData, mem};
use traits::{body_codec, grost::*, groto::*, groto_lazy::*, vec_lists};

type Val<T> = <T as Encodable<Groto>>::Value;
type Sing<T> = <T as Encodable<Groto>>::Single;
type Elem<T> = <T as Encodable<Groto>>::Element;
type Items<T> = ListMarker<Elem<T>>;
type Obj<T> = ObjectMarker<Page<T>>;
type Sel<T> = PageSelector<<T as Selectable>::Selector>;

/// The one classifier: the decode loops, the check, the rescan and `unknown_fields` all ask it. A
/// generic message matches the tag and then compares the wire type, because a pattern cannot hold a
/// constant that depends on `T`.
fn field_of<T: Encodable<Groto>>(key: Key) -> Option<(PageIndex, Form)> {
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
  T: Encodable<Groto>,
  VM: Wire<Groto, Selector = <T as Selectable>::Selector>,
  E: PartialEncode<Groto, Sing<T>>,
  I: PartialEncode<Groto, Items<T>> + EachRef<E>,
  V: PartialEncode<Groto, VM>,
  N: PartialEncode<Groto, Val<T>>,
{
  let all = Sel::<T>::ALL;
  let sel = sel.unwrap_or(&all);
  put_selected::<Items<T>, I>(b, 1, p.items, sel.items(), cx)?;
  put_selected::<VM, V>(b, 2, p.maybe, sel.maybe(), cx)?;
  put_selected::<Val<T>, N>(b, 3, p.first, sel.first(), cx)?;
  match sel.feed() {
    Want::Nothing => Ok(()),
    Want::Everything => put_stream::<Sing<T>, E, I>(b, 4, p.feed, &Whole, cx),
    Want::Part(part) => put_stream::<Sing<T>, E, I>(b, 4, p.feed, &Select(part), cx),
  }
}
fn forward_fields<T, VM, E, I, V, N>(
  p: Parts<'_, I, V, N>,
  b: &mut Vec<u8>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  T: Encodable<Groto>,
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

// A page is written whatever `T` borrows. Its other shapes, and its decoders, ask for all of `T`.
body_codec!([T: EncodeParam<Scope, Groto>] Page<T>, Obj<T>, |s, sel, b, cx| {
  let p = Parts { items: Some(&s.items), maybe: Some(&s.maybe), first: Some(&s.first), feed: Some(&s.feed) };
  encode_fields::<T, Sing<T>, T, _, _, _>(p, sel, b, cx)
});
body_codec!([T: Param<Scope, Groto>] PartialPage<T>, Obj<T>, |s, sel, b, cx| {
  let p = Parts { items: s.items.as_ref(), maybe: s.maybe.as_ref(), first: s.first.as_ref(), feed: s.feed.as_ref() };
  encode_fields::<T, Val<T>, <T as OwnedShape>::Partial, _, _, _>(p, sel, b, cx)
});
body_codec!(['a, T: Param<Scope, Groto> + 'a] PageRef<'a, T>, Obj<T>, |s, sel, b, cx| {
  encode_fields::<T, Sing<T>, <T as Shape<Groto>>::Ref<'a>, _, _, _>(s.parts(), sel, b, cx)
});
body_codec!(['a, T: Param<Scope, Groto> + 'a] PartialPageRef<'a, T>, Obj<T>, |s, sel, b, cx| {
  encode_fields::<T, Val<T>, <T as Shape<Groto>>::PartialRef<'a>, _, _, _>(s.parts(), sel, b, cx)
});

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
            || <T as OwnedShape>::absent(),
          )?
        }
        None => b.skip(key)?,
      }
    }
    Ok(Page {
      items: items.list.ok_or("Page.items")?,
      maybe: match maybe {
        Some(v) => v,
        None => <T as OwnedShape>::absent().ok_or("Page.maybe")?,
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
    type Part<T> = <T as OwnedShape>::Partial;
    type PartValue<T> = <T as OwnedShape>::PartialValue;
    let mut b = r.sub()?;
    let (mut items, mut feed) = (
      Fill::<Vec<Part<T>>>::default(),
      Fill::<Vec<Part<T>>>::default(),
    );
    let (mut maybe, mut first) = (None, None);
    loop {
      let start = b.pos();
      let Some(key) = b.key()? else { break };
      let field = field_of::<T>(key).filter(|(f, _)| sel.contains(*f));
      let through = |f| sel.want(f).through();
      match field {
        Some((PageIndex::Maybe, form)) => {
          one_value(form)?;
          maybe = Some(
            <PartValue<T> as PartialDecode<'de, Groto, Val<T>>>::partial_decode(
              &mut b,
              &*through(PageIndex::Maybe),
              cx,
            )?,
          )
        }
        Some((PageIndex::First, form)) => {
          one_value(form)?;
          first = Some(
            <PartValue<T> as PartialDecode<'de, Groto, Val<T>>>::partial_decode(
              &mut b,
              &*through(PageIndex::First),
              cx,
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
                &*through(f),
                cx,
              )
            },
            |r, cx| {
              <Part<T> as PartialDecode<'de, Groto, Sing<T>>>::partial_decode(r, &*through(f), cx)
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

/// Fields are private. Every write goes through a setter, and `*_mut` marks the message as it
/// lends. A full shape holds every field here and below, so nothing in it is ever skipped.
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
      undecoded(self.meta.source, |key| field_of::<T>(key).is_none())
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
  /// `maybe` is a `T`, and nobody can say here whether that is a message, or what it left out.
  pub fn set_maybe(&mut self, v: Option<<T as Shape<Groto>>::PartialRefValue<'a>>) {
    *self.maybe_mut() = v;
  }
  pub fn maybe_mut(&mut self) -> &mut Option<<T as Shape<Groto>>::PartialRefValue<'a>> {
    self.meta.set_message(true);
    self.held |= bit(PageIndex::Maybe);
    &mut self.maybe
  }
  /// Checks what decoding skipped, here and below, and remembers that it passed.
  pub fn validate(&mut self, ctx: &Context) -> Result<(), EncodeError> {
    <Self as Forward<Groto, Obj<T>>>::check(self, ctx)?;
    self.meta.checked = true;
    Ok(())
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
/// Reads each record whose field is not in `held`, by the field's own type, and keeps nothing. It
/// asks for the form of each value, at every depth. A field that is missing or that comes twice is
/// no matter here.
fn check_fields<T: Param<Scope, Groto>>(
  mut b: Reader<'_>,
  held: u8,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<(), DecodeError> {
  while let Some(key) = b.key()? {
    match field_of::<T>(key).filter(|(f, _)| held & bit(*f) == 0) {
      None => b.skip(key)?,
      Some((PageIndex::Maybe | PageIndex::First, form)) => check_value::<T>(form, &mut b, cx)?,
      Some((PageIndex::Items | PageIndex::Feed, form)) => check_list::<T>(form, &mut b, cx)?,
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
    if !self.meta.unchecked() {
      return Ok(());
    }
    #[cfg(test)]
    crate::tests::note_a_check();
    if self.meta.unselected {
      let mut cx = DecodeCx::<Groto>::new(ctx, usize::MAX);
      check_fields::<T>(Reader::new(self.meta.source), self.held, &mut cx)?
    }
    if self.meta.below {
      for v in [&self.items, &self.feed].into_iter().flatten() {
        <<T as Shape<Groto>>::PartialListRef<'a> as Forward<Groto, Items<T>>>::check(v, ctx)?
      }
      for v in [&self.maybe, &self.first].into_iter().flatten() {
        <<T as Shape<Groto>>::PartialRefValue<'a> as Forward<Groto, Val<T>>>::check(v, ctx)?
      }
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
      let mine = |key| field_of::<T>(key).is_some_and(|(f, _)| self.held & bit(f) != 0);
      for raw in undecoded(self.meta.source, |key| !mine(key)) {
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
    type Pv<T> = <T as OwnedShape>::PartialValue;
    type Pl<T> = Vec<<T as OwnedShape>::Partial>;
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
    keep_field(&mut self.items, sel.items())?;
    keep_field(&mut self.maybe, sel.maybe())?;
    keep_field(&mut self.first, sel.first())?;
    keep_field(&mut self.feed, sel.feed())?;
    let kept = FIELDS
      .into_iter()
      .filter(|f| sel.contains(*f))
      .fold(0, |b, f| b | bit(f));
    // The source still holds what the shape let go, here and in a value that was narrowed inside.
    self.meta.unselected |= self.held & !kept != 0;
    self.held &= kept;
    self.meta.below |= FIELDS
      .into_iter()
      .any(|f| self.held & bit(f) != 0 && !sel.want(f).is_everything());
    Ok(())
  }
}

// --- the lazy shapes: a handle on the body
pub struct LazyPageRef<RB, T> {
  at: Handle<RB, 4>,
  _t: PhantomData<fn() -> T>,
}
pub struct LazyPartialPageRef<RB, T: Selectable> {
  at: Handle<RB, 4>,
  sel: PageSelector<T::Selector>,
}
impl<RB: Chunk, T: Param<Scope, Groto>> LazyPageRef<RB, T> {
  fn new(body: RB, cx: &DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    Ok(Self {
      at: Handle::new(body, cx, |key| field_of::<T>(key).map(|(_, form)| form))?,
      _t: PhantomData,
    })
  }
  /// `None`: the field is missing.
  pub fn maybe(&self) -> Result<Option<<T as Shape<Groto>>::Lazy<RB>>, DecodeError> {
    self.at.value::<T>(2)
  }
  pub fn items(&self) -> Result<LazyList<RB, T>, DecodeError> {
    self.at.list::<T>(1)
  }
  pub fn feed(&self) -> Result<LazyList<RB, T>, DecodeError> {
    self.at.list::<T>(4)
  }
}
impl<RB: Chunk, T: Param<Scope, Groto>> LazyPartialPageRef<RB, T> {
  fn new(body: RB, sel: Sel<T>, cx: &DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    Ok(Self {
      at: Handle::new(body, cx, |key| field_of::<T>(key).map(|(_, form)| form))?,
      sel,
    })
  }
  /// `None`: the field is missing, or was not selected.
  pub fn maybe(&self) -> Result<Option<<T as Shape<Groto>>::LazyPartial<RB>>, DecodeError> {
    self.at.partial_value::<T>(2, self.sel.maybe())
  }
  pub fn items(&self) -> Result<Option<LazyPartialList<RB, T>>, DecodeError> {
    self.at.partial_list::<T>(1, self.sel.items())
  }
  pub fn feed(&self) -> Result<Option<LazyPartialList<RB, T>>, DecodeError> {
    self.at.partial_list::<T>(4, self.sel.feed())
  }
}
impl<RB: Chunk, T: Param<Scope, Groto>> LazyShape<Groto, Page<T>> for LazyPageRef<RB, T> {
  fn validate(&mut self, cx: &mut DecodeCx<'_, Groto>) -> Result<(), DecodeError> {
    check_fields::<T>(self.at.reader(), 0, cx)
  }
  fn to_eager<'a>(&'a self, cx: &mut DecodeCx<'_, Groto>) -> Result<PageRef<'a, T>, DecodeError>
  where
    Page<T>: 'a,
  {
    read_ref::<T>(self.at.reader(), cx)
  }
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Page<T>, DecodeError> {
    let r = read_ref::<T>(self.at.reader(), cx)?;
    <PageRef<'_, T> as IntoOwnedShape<Groto, Page<T>>>::to_owned_shape(&r, cx)
  }
}
impl<RB: Chunk, T: Param<Scope, Groto>> LazyPartialShape<Groto, Page<T>>
  for LazyPartialPageRef<RB, T>
{
  fn validate(&mut self, cx: &mut DecodeCx<'_, Groto>) -> Result<(), DecodeError> {
    check_fields::<T>(self.at.reader(), 0, cx)
  }
  fn to_eager<'a>(
    &'a self,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PartialPageRef<'a, T>, DecodeError>
  where
    Page<T>: 'a,
  {
    read_partial_ref::<T>(self.at.reader(), &self.sel, cx)
  }
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<PartialPage<T>, DecodeError> {
    let r = read_partial_ref::<T>(self.at.reader(), &self.sel, cx)?;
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
    meta: Meta::new(b.since(0), unknown, false, false),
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
  let before = mem::take(&mut cx.skipped);
  let through = |f| sel.want(f).through();
  loop {
    let start = b.pos();
    let Some(key) = b.key()? else { break };
    let field = field_of::<T>(key);
    match field.filter(|(f, _)| sel.contains(*f)) {
      Some((PageIndex::Maybe, form)) => {
        one_value(form)?;
        maybe = Some(<T as Shape<Groto>>::decode_partial_ref(
          &mut b,
          &*through(PageIndex::Maybe),
          cx,
        )?)
      }
      Some((PageIndex::First, form)) => {
        one_value(form)?;
        first = Some(<T as Shape<Groto>>::decode_partial_ref(
          &mut b,
          &*through(PageIndex::First),
          cx,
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
          |r, cx| <Vec<T> as Shape<Groto>>::decode_partial_ref(r, &*through(f), cx),
          |r, cx| <T as Shape<Groto>>::decode_partial_ref_single(r, &*through(f), cx),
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
  // A message inside left its own answer there, whether or not `T` says that it is one.
  let below = cx.skipped;
  cx.skipped = before | unselected | below;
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
    meta: Meta::new(b.since(0), unknown, unselected, below),
  })
}
impl<T: EncodeParam<Scope, Groto>> Encodable<Groto> for Page<T> {
  type Value = Obj<T>;
  type Single = Obj<T>;
  type Element = Obj<T>;
  const STREAM_ELEMENT: Option<WireType> = None;
}
impl<T: Param<Scope, Groto>> Shape<Groto> for Page<T> {
  fn check_form(
    r: &mut Reader<'_>,
    _: Place,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<(), DecodeError> {
    check_fields::<T>(r.sub()?, 0, cx)
  }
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
  /// `bytes` is the value with its length, and is the same in every place. The handle keeps the
  /// body alone.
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
pub fn decode<'a, T: Param<Scope, Groto> + 'a>(
  body: &'a [u8],
  ctx: &Context,
) -> Result<PageRef<'a, T>, DecodeError> {
  read_ref::<T>(Reader::new(body), &mut DecodeCx::new(ctx, 1 << 20))
}
pub fn partial_decode<'a, T: Param<Scope, Groto> + 'a>(
  body: &'a [u8],
  sel: &Sel<T>,
  ctx: &Context,
) -> Result<PartialPageRef<'a, T>, DecodeError> {
  read_partial_ref::<T>(Reader::new(body), sel, &mut DecodeCx::new(ctx, 1 << 20))
}
