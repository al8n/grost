//! What the binary flavor's lazy shapes are made of. A list is a handle on one packed record, or on
//! the stretch of its message that holds a stream. An element is skipped by its length, and nothing
//! is allocated.
use crate::{grost::*, groto::*};
use core::marker::PhantomData;

type Sing<T> = <T as Encodable<Groto>>::Single;
type Elem<T> = <T as Encodable<Groto>>::Element;

pub enum ListAt<RB> {
  Packed(RB),
  Stream { stretch: RB, tag: u32 },
}
/// Hands out each element's bytes and where they stand. `None` is a null.
fn walk<RB: Chunk, T: Shape<Groto>>(
  at: &ListAt<RB>,
  mut f: impl FnMut(Option<(RB, Place)>) -> Result<(), DecodeError>,
) -> Result<(), DecodeError> {
  match at {
    ListAt::Packed(record) => {
      let mut r = Reader::new(record.buffer());
      r.varint32()?; // the total: the parent's walk skipped by it
      let (n, nulls) = header(&mut r, <Elem<T> as Marker>::NULLABLE)?;
      let valid = if nulls {
        Some(bitmap(&mut r, n)?)
      } else {
        None
      };
      for i in 0..n {
        let start = r.pos();
        skip_column::<Elem<T>>(&mut r, 1)?;
        f(is_valid(valid, i).then(|| (record.segment(start..r.pos()), Place::Element)))?;
      }
      r.end()
    }
    ListAt::Stream { stretch, tag } => {
      let mut r = Reader::new(stretch.buffer());
      while let Some(key) = r.key()? {
        let form = if key.tag == *tag {
          list_form::<Sing<T>>(key)
        } else {
          None
        };
        if form == Some(Form::NullElement) {
          r.sub()?.end()?;
          if !<Sing<T> as Marker>::NULLABLE {
            return Err("null element");
          }
          f(None)?;
          continue;
        }
        let start = r.pos();
        r.skip(key)?;
        if form == Some(Form::Element) {
          f(Some((stretch.segment(start..r.pos()), Place::Single)))?
        }
      }
      Ok(())
    }
  }
}

pub struct LazyList<RB, T> {
  at: ListAt<RB>,
  ctx: Context,
  budget: usize,
  _t: PhantomData<fn() -> T>,
}
impl<RB: Chunk, T: Shape<Groto>> LazyList<RB, T> {
  pub fn new(at: ListAt<RB>, ctx: &Context, budget: usize) -> Self {
    Self {
      at,
      ctx: ctx.clone(),
      budget,
      _t: PhantomData,
    }
  }
  /// Each element, not yet decoded. `None` is a null.
  pub fn each(
    &self,
    mut f: impl FnMut(Option<<T as Shape<Groto>>::Lazy<RB>>) -> Result<(), DecodeError>,
  ) -> Result<(), DecodeError> {
    let cx = DecodeCx::<Groto>::new(&self.ctx, self.budget);
    walk::<RB, T>(&self.at, |e| {
      f(match e {
        Some((bytes, place)) => Some(<T as Shape<Groto>>::lazy(bytes, place, &cx)?),
        None => None,
      })
    })
  }
}
/// The same, with the selector each element is read through.
pub struct LazyPartialList<RB, T: Selectable> {
  at: ListAt<RB>,
  sel: T::Selector,
  ctx: Context,
  budget: usize,
  _t: PhantomData<fn() -> T>,
}
impl<RB: Chunk, T: Shape<Groto>> LazyPartialList<RB, T> {
  pub fn new(
    at: ListAt<RB>,
    sel: <T as Selectable>::Selector,
    ctx: &Context,
    budget: usize,
  ) -> Self {
    Self {
      at,
      sel,
      ctx: ctx.clone(),
      budget,
      _t: PhantomData,
    }
  }
  pub fn each(
    &self,
    mut f: impl FnMut(Option<<T as Shape<Groto>>::LazyPartial<RB>>) -> Result<(), DecodeError>,
  ) -> Result<(), DecodeError> {
    let cx = DecodeCx::<Groto>::new(&self.ctx, self.budget);
    walk::<RB, T>(&self.at, |e| {
      f(match e {
        Some((bytes, place)) => Some(<T as Shape<Groto>>::lazy_partial(
          bytes,
          place,
          self.sel.clone(),
          &cx,
        )?),
        None => None,
      })
    })
  }
}

// --- the handle of a message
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
/// What every lazy message holds: its body, where each of its `N` fields stands, and what is left
/// of the budget. The fields are numbered from 1.
pub struct Handle<RB, const N: usize> {
  body: RB,
  at: [Option<At>; N],
  ctx: Context,
  budget: usize,
}
impl<RB: Chunk, const N: usize> Handle<RB, N> {
  /// One walk over the body, which finds framing errors. `form_of` says which records are of a
  /// known field.
  pub fn new(
    body: RB,
    cx: &DecodeCx<'_, Groto>,
    form_of: impl Fn(Key) -> Option<Form>,
  ) -> Result<Self, DecodeError> {
    let mut at = [None; N];
    let mut r = Reader::new(body.buffer());
    loop {
      let record = r.pos();
      let Some(key) = r.key()? else { break };
      let value = r.pos();
      r.skip(key)?;
      let Some(form) = form_of(key) else { continue };
      let place: &mut Option<At> = &mut at[key.tag as usize - 1];
      let (found, start) = match (*place, form) {
        (None, Form::Value) => (Found::Value, value),
        (None, Form::Packed) => (Found::Packed, value),
        (None, Form::Element | Form::NullElement) => (Found::Stream(form), record),
        (Some(first), Form::Element | Form::NullElement)
          if matches!(first.found, Found::Stream(_)) =>
        {
          (first.found, first.start)
        }
        (Some(_), _) => (Found::Twice, record),
      };
      let end = r.pos();
      *place = Some(At { found, start, end });
    }
    Ok(Self {
      body,
      at,
      ctx: cx.ctx.clone(),
      budget: cx.budget,
    })
  }
  /// The body, for a decoder that reads all of it.
  pub fn reader(&self) -> Reader<'_> {
    Reader::new(self.body.buffer())
  }
  fn cx(&self) -> DecodeCx<'_, Groto> {
    DecodeCx::new(&self.ctx, self.budget)
  }
  fn value_at(&self, tag: u32) -> Result<Option<RB>, DecodeError> {
    let Some(At { found, start, end }) = self.at[tag as usize - 1] else {
      return Ok(None);
    };
    match found {
      Found::Value => Ok(Some(self.body.segment(start..end))),
      // A field that holds one value takes no element.
      Found::Stream(first) => Err(one_value(first).err().unwrap_or("duplicate field")),
      Found::Packed | Found::Twice => Err("duplicate field"),
    }
  }
  fn list_at(&self, tag: u32) -> Result<Option<ListAt<RB>>, DecodeError> {
    let Some(At { found, start, end }) = self.at[tag as usize - 1] else {
      return Ok(None);
    };
    let bytes = self.body.segment(start..end);
    match found {
      Found::Packed => Ok(Some(ListAt::Packed(bytes))),
      Found::Stream(_) => Ok(Some(ListAt::Stream {
        stretch: bytes,
        tag,
      })),
      Found::Value | Found::Twice => Err("duplicate field"),
    }
  }
  /// The field under `tag`, which holds one `T`. `None`: it is missing.
  pub fn value<T: Shape<Groto>>(
    &self,
    tag: u32,
  ) -> Result<Option<<T as Shape<Groto>>::Lazy<RB>>, DecodeError> {
    let Some(bytes) = self.value_at(tag)? else {
      return Ok(None);
    };
    <T as Shape<Groto>>::lazy(bytes, Place::Single, &self.cx()).map(Some)
  }
  /// What is wanted of it. `None`: it is missing, or was not selected.
  pub fn partial_value<T: Shape<Groto>>(
    &self,
    tag: u32,
    want: Want<'_, <T as Selectable>::Selector>,
  ) -> Result<Option<<T as Shape<Groto>>::LazyPartial<RB>>, DecodeError> {
    if want.is_nothing() {
      return Ok(None);
    }
    let Some(bytes) = self.value_at(tag)? else {
      return Ok(None);
    };
    let sel = want.through().into_owned();
    <T as Shape<Groto>>::lazy_partial(bytes, Place::Single, sel, &self.cx()).map(Some)
  }
  /// The field under `tag`, which holds a list of `T`.
  pub fn list<T: Shape<Groto>>(&self, tag: u32) -> Result<LazyList<RB, T>, DecodeError> {
    let at = self.list_at(tag)?.ok_or("a missing list")?;
    Ok(LazyList::new(at, &self.ctx, self.budget))
  }
  /// What is wanted of each element. `None`: the field is missing, or was not selected.
  pub fn partial_list<T: Shape<Groto>>(
    &self,
    tag: u32,
    want: Want<'_, <T as Selectable>::Selector>,
  ) -> Result<Option<LazyPartialList<RB, T>>, DecodeError> {
    if want.is_nothing() {
      return Ok(None);
    }
    let at = self.list_at(tag)?;
    let sel = want.through().into_owned();
    Ok(at.map(|at| LazyPartialList::new(at, sel, &self.ctx, self.budget)))
  }
}
/// The body of a message that stands behind its length. The length was checked by whoever cut the
/// value out.
pub fn body_of<RB: Chunk>(value: RB) -> RB {
  let mut r = Reader::new(value.buffer());
  let head = r.varint32().map_or(0, |_| r.pos());
  let end = value.buffer().len();
  value.segment(head..end)
}
