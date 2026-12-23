//! What the generator writes for this type, the part that names no flavor:
//! `type Page<T> { items: [T]!  maybe: T  first: T!  feed: [T]! @grost(stream: true) }`
use crate::{NonNull, Scope};
use traits::{grost::*, message_selector};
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
pub struct PartialPage<T: OwnedShape> {
  pub items: Option<Vec<T::Partial>>,
  pub maybe: Option<T::PartialValue>,
  pub first: Option<T::PartialValue>,
  pub feed: Option<Vec<T::Partial>>,
}

// One selector type for all fields, though two hold elements, `maybe` a `T` and `first` a `T!`.
message_selector!(PageSelector [S] PageIndex 1 {
  items set_items: S = Items 0,
  maybe set_maybe: S = Maybe 1,
  first set_first: S = First 2,
  feed set_feed: S = Feed 3,
});
impl<S: Selector> PageSelector<S> {
  /// The same as the method of the field, where a loop knows its index alone.
  pub fn want(&self, field: PageIndex) -> Want<'_, S> {
    match field {
      PageIndex::Items => self.items(),
      PageIndex::Maybe => self.maybe(),
      PageIndex::First => self.first(),
      PageIndex::Feed => self.feed(),
    }
  }
}

impl<T: Arg<Scope>> Selectable for Page<T> {
  type Selector = PageSelector<T::Selector>;
  type Null = Never;
}
impl<T: OwnedArg<Scope>> OwnedShape for Page<T> {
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
      items: <Vec<T> as OwnedShape>::complete(p.items.ok_or("Page.items")?)?,
      maybe: match p.maybe {
        Some(v) => T::complete_value(v)?,
        None => T::absent().ok_or("Page.maybe")?,
      },
      first: <NonNull<T> as OwnedShape>::complete_value(p.first.ok_or("Page.first")?)?,
      feed: <Vec<T> as OwnedShape>::complete(p.feed.ok_or("Page.feed")?)?,
    })
  }
  fn complete_value(p: PartialPage<T>) -> Result<Self, Incomplete> {
    Self::complete(p)
  }
}
impl<T: OwnedArg<Scope>> From<Page<T>> for PartialPage<T> {
  fn from(p: Page<T>) -> Self {
    p.into_partial()
  }
}
impl<T: OwnedArg<Scope>> TryFrom<PartialPage<T>> for Page<T> {
  type Error = Incomplete;
  fn try_from(p: PartialPage<T>) -> Result<Self, Incomplete> {
    <Self as OwnedShape>::complete(p)
  }
}
impl<T: Arg<Scope>> Message for Page<T> {
  type Index = PageIndex;
  const NAME: &'static str = "Page";
  fn selects(sel: &Self::Selector, field: PageIndex) -> bool {
    sel.contains(field)
  }
}

impl<T: OwnedShape> Keep<PageSelector<T::Selector>> for PartialPage<T> {
  fn keep(&mut self, sel: &PageSelector<T::Selector>) -> Result<(), Edited> {
    keep_field(&mut self.items, sel.items())?;
    keep_field(&mut self.maybe, sel.maybe())?;
    keep_field(&mut self.first, sel.first())?;
    keep_field(&mut self.feed, sel.feed())
  }
}
