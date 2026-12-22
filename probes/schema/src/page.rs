//! What the generator writes for this type, the part that names no flavor:
//! `type Page<T> { items: [T]!  maybe: T  first: T!  feed: [T]! @grost(stream: true) }`
use crate::{NonNull, Scope};
use traits::grost::*;
use vitrina::Nullness;

#[derive(Clone, Debug, PartialEq)]
pub struct Page<T: Nullness<Scope>> {
  pub items: Vec<T>,
  pub maybe: T,
  pub first: T::NonNull,
  pub feed: Vec<T>,
}
/// One type under every flavor. `maybe: T` and `first: T!` have the same partial value.
#[derive(Clone, Debug, PartialEq)]
pub struct PartialPage<T: Selectable> {
  pub items: Option<Vec<T::Partial>>,
  pub maybe: Option<T::PartialValue>,
  pub first: Option<T::PartialValue>,
  pub feed: Option<Vec<T::Partial>>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u32)]
pub enum PageIndex {
  Items = 1,
  Maybe = 2,
  First = 3,
  Feed = 4,
}
impl From<PageIndex> for u32 {
  fn from(i: PageIndex) -> u32 {
    i as u32
  }
}

/// One selector type for all fields, though two hold elements, `maybe` a `T` and `first` a `T!`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PageSelector<S> {
  pub items: S,
  pub maybe: S,
  pub first: S,
  pub feed: S,
}
impl<S: Selector> Selector for PageSelector<S> {
  const ALL: Self = Self {
    items: S::ALL,
    maybe: S::ALL,
    first: S::ALL,
    feed: S::ALL,
  };
  const NONE: Self = Self {
    items: S::NONE,
    maybe: S::NONE,
    first: S::NONE,
    feed: S::NONE,
  };
  fn is_all(&self) -> bool {
    self.parts().iter().all(|s| s.is_all())
  }
  fn is_none(&self) -> bool {
    self.parts().iter().all(|s| s.is_none())
  }
  fn is_subset_of(&self, w: &Self) -> bool {
    self
      .parts()
      .iter()
      .zip(w.parts())
      .all(|(s, w)| s.is_subset_of(w))
  }
}
impl<S: Selector> PageSelector<S> {
  fn parts(&self) -> [&S; 4] {
    [&self.items, &self.maybe, &self.first, &self.feed]
  }
  /// The sub-selection of one field.
  pub fn of(&self, field: PageIndex) -> &S {
    match field {
      PageIndex::Items => &self.items,
      PageIndex::Maybe => &self.maybe,
      PageIndex::First => &self.first,
      PageIndex::Feed => &self.feed,
    }
  }
  pub fn contains(&self, field: PageIndex) -> bool {
    !self.of(field).is_none()
  }
}

impl<T: Arg<Scope>> Selectable for Page<T> {
  type Selector = PageSelector<T::Selector>;
  type Null = Never;
  type Partial = PartialPage<T>;
  type PartialValue = PartialPage<T>;
  fn absent() -> Option<Self> {
    None
  }
  fn into_partial(self) -> PartialPage<T> {
    PartialPage {
      items: self.items.into_partial_value(),
      maybe: self.maybe.into_partial_value(),
      first: self.first.into_partial_value(),
      feed: self.feed.into_partial_value(),
    }
  }
  fn into_partial_value(self) -> Option<PartialPage<T>> {
    Some(self.into_partial())
  }
  fn complete(p: PartialPage<T>) -> Result<Self, Incomplete> {
    Ok(Page {
      items: <Vec<T> as Selectable>::complete(p.items.ok_or("Page.items")?)?,
      maybe: match p.maybe {
        Some(v) => T::complete_value(v)?,
        None => T::absent().ok_or("Page.maybe")?,
      },
      first: <NonNull<T> as Selectable>::complete_value(p.first.ok_or("Page.first")?)?,
      feed: <Vec<T> as Selectable>::complete(p.feed.ok_or("Page.feed")?)?,
    })
  }
  fn complete_value(p: PartialPage<T>) -> Result<Self, Incomplete> {
    Self::complete(p)
  }
}
impl<T: Arg<Scope>> From<Page<T>> for PartialPage<T> {
  fn from(p: Page<T>) -> Self {
    p.into_partial()
  }
}
impl<T: Arg<Scope>> TryFrom<PartialPage<T>> for Page<T> {
  type Error = Incomplete;
  fn try_from(p: PartialPage<T>) -> Result<Self, Incomplete> {
    <Self as Selectable>::complete(p)
  }
}
impl<T: Arg<Scope>> Message for Page<T> {
  type Index = PageIndex;
  const NAME: &'static str = "Page";
  fn selects(sel: &Self::Selector, field: PageIndex) -> bool {
    sel.contains(field)
  }
}

/// Drops a field whose sub-selection is empty, and narrows the rest.
pub fn keep_field<S: Selector, V: Keep<S>>(field: &mut Option<V>, sel: &S) -> Result<(), Edited> {
  if sel.is_none() {
    *field = None
  }
  Keep::keep(field, sel)
}
impl<T: Selectable> Keep<PageSelector<T::Selector>> for PartialPage<T> {
  fn keep(&mut self, sel: &PageSelector<T::Selector>) -> Result<(), Edited> {
    keep_field(&mut self.items, &sel.items)?;
    keep_field(&mut self.maybe, &sel.maybe)?;
    keep_field(&mut self.first, &sel.first)?;
    keep_field(&mut self.feed, &sel.feed)
  }
}
