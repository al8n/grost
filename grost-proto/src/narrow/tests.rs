#[cfg(not(feature = "std"))]
extern crate std;

use std::string::ToString;

use super::*;
use crate::limits::Limits;

crate::message_selector! {
  /// Of a message with two numbers.
  InnerSelector [] InnerIndex 1 {
    x want_x set_x: () = X 0,
    y want_y set_y: () = Y 1,
  }
}

crate::message_selector! {
  /// Of a message with a number, and a message.
  OuterSelector [] OuterIndex 1 {
    id want_id set_id: () = Id 0,
    inner want_inner set_inner: InnerSelector = Inner 1,
  }
}

#[derive(Debug, Clone, PartialEq)]
struct PartialInner {
  x: Option<u32>,
  y: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
struct PartialOuter {
  id: Option<u32>,
  inner: Option<PartialInner>,
  /// Set by a setter, which this message does not have.
  edited: bool,
}

impl Keep<InnerSelector> for PartialInner {
  fn keep(&mut self, sel: &InnerSelector) -> Result<(), Edited> {
    keep_field(&mut self.x, sel.want_x())?;
    keep_field(&mut self.y, sel.want_y())
  }
}

impl Keep<OuterSelector> for PartialOuter {
  fn keep(&mut self, sel: &OuterSelector) -> Result<(), Edited> {
    if self.edited {
      return Err(Edited);
    }
    keep_field(&mut self.id, sel.want_id())?;
    keep_field(&mut self.inner, sel.want_inner())
  }
}

const OUTER: PartialOuter = PartialOuter {
  id: Some(1),
  inner: Some(PartialInner {
    x: Some(2),
    y: Some(3),
  }),
  edited: false,
};

fn inner(part: InnerSelector) -> OuterSelector {
  let mut sel = OuterSelector::NONE;
  sel.set_inner(part).unwrap();
  sel
}

#[test]
fn narrowed() {
  let x = inner(InnerSelector::of(&[InnerIndex::X]));
  let y = inner(InnerSelector::of(&[InnerIndex::Y]));
  let only_x = PartialOuter {
    id: None,
    inner: Some(PartialInner {
      x: Some(2),
      y: None,
    }),
    edited: false,
  };
  let all = &OuterSelector::ALL;
  assert_eq!(narrow(OUTER, all, all), Ok(OUTER));
  assert_eq!(narrow(OUTER, all, &x), Ok(only_x.clone()));

  let id = OuterSelector::of(&[OuterIndex::Id]);
  let part = narrow(OUTER, all, &id).unwrap();
  assert_eq!((part.id, part.inner), (Some(1), None));

  // More than there was: another part, a whole field, or what a later version adds.
  let every = OuterSelector::of(&[OuterIndex::Id, OuterIndex::Inner]);
  for (had, want) in [(&x, &y), (&x, &id), (&x, &every), (&every, all)] {
    let refused = narrow(only_x.clone(), had, want).unwrap_err();
    assert_eq!(refused.kind(), NotNarrowedKind::MoreWanted);
    assert_eq!(
      refused.to_string(),
      "more is wanted than the shape was read through"
    );
    assert_eq!(refused.into_shape(), only_x);
  }
}

#[test]
fn a_shape_that_was_changed() {
  let mut outer = OUTER;
  outer.edited = true;
  let id = OuterSelector::of(&[OuterIndex::Id]);
  let refused = narrow(outer.clone(), &OuterSelector::ALL, &id).unwrap_err();
  assert_eq!(refused.kind(), NotNarrowedKind::Edited(Edited));
  assert_eq!(refused.to_string(), Edited.to_string());
  assert_eq!(refused.into_shape(), outer);
}

#[test]
fn a_field_that_is_completed() {
  let budget = &mut Budget::new(Limits::DEFAULT.with_element_memory(0));
  assert_eq!(complete_field::<u32, _>(Some(7), "Outer.id", budget), Ok(7));
  assert_eq!(
    complete_field::<u32, _>(None, "Outer.id", budget),
    Err(Incomplete::new("Outer.id").into())
  );
  assert_eq!(
    complete_field::<Option<u32>, _>(None, "Outer.id", budget),
    Ok(None)
  );
  assert_eq!(
    complete_field::<Option<u32>, _>(Some(7), "Outer.id", budget),
    Ok(Some(7))
  );
}
