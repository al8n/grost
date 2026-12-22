//! A list in the binary flavor's lazy shapes: a handle on one packed record, or on the stretch of
//! the parent that holds a stream. An element is skipped by its length, and nothing is allocated.
use crate::{grost::*, groto::*};
use core::marker::PhantomData;

type Sing<T> = <T as Shape<Groto>>::Single;
type Elem<T> = <T as Shape<Groto>>::Element;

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
    let cx = DecodeCx::<Groto> {
      ctx: &self.ctx,
      budget: self.budget,
    };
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
    let cx = DecodeCx::<Groto> {
      ctx: &self.ctx,
      budget: self.budget,
    };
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
