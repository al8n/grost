//! All the numbers of a type, and the place of each.
//!
//! A field, or a member of a union, has a place: the rank of its number among all the numbers that
//! the type has or once had. So a number that is gone is still counted.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
  entry::Spanned,
  field::MAX_TAG,
  refusal::{Refusal, RefusalKind},
};

/// What carries the numbers of a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carrier {
  /// The fields of a message or an interface.
  Fields,
  /// The members of a union.
  Members,
}

impl Carrier {
  /// The refusal of a number that is out of range.
  pub(crate) const fn out_of_range(self, number: i128) -> Option<RefusalKind> {
    match self {
      Self::Fields if number < 1 || number > MAX_TAG as i128 => Some(RefusalKind::TagRange),
      Self::Members if number < 1 => Some(RefusalKind::MemberNumberZero),
      Self::Members if number > u32::MAX as i128 => Some(RefusalKind::MemberNumberRange),
      _ => None,
    }
  }
}

/// All the numbers of a type, those that it reserves too. The place of a number is its rank among
/// them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
  numbers: Vec<u32>,
}

impl Places {
  /// In ascending order.
  pub fn numbers(&self) -> &[u32] {
    &self.numbers
  }

  /// The place of `number`.
  pub fn of(&self, number: u32) -> Option<u32> {
    let place = self.numbers.binary_search(&number).ok()?;
    u32::try_from(place).ok()
  }
}

/// Looks at all the numbers of one type, each with the name of its field or member.
///
/// # Errors
///
/// A number that is out of range, one that stands twice, and one that the type reserves.
pub fn places<'m, S: Clone + 'm>(
  carrier: Carrier,
  numbers: impl IntoIterator<Item = (&'m str, &'m Spanned<u32, S>)>,
  reserved: &[Spanned<u32, S>],
) -> Result<Places, Vec<Refusal<S>>> {
  let mut refusals = Vec::new();
  let mut refuse = |kind: RefusalKind, span: &S| {
    refusals.push(Refusal::new(kind, span.clone()));
  };
  let mut gone = BTreeSet::new();
  for number in reserved {
    let value = *number.value();
    if let Some(kind) = carrier.out_of_range(value.into()) {
      refuse(kind, number.span());
    } else if !gone.insert(value) {
      refuse(RefusalKind::ReservedTwice(value), number.span());
    }
  }
  let mut taken: BTreeMap<u32, &str> = BTreeMap::new();
  for (name, number) in numbers {
    let value = *number.value();
    if let Some(kind) = carrier.out_of_range(value.into()) {
      refuse(kind, number.span());
    } else if gone.contains(&value) {
      refuse(RefusalKind::Reserved(value, carrier), number.span());
    } else if let Some(&owner) = taken.get(&value) {
      let owner = owner.to_owned();
      let kind = match carrier {
        Carrier::Fields => RefusalKind::TagTaken(value, owner),
        Carrier::Members => RefusalKind::NumberTaken(value.into(), owner),
      };
      refuse(kind, number.span());
    } else {
      taken.insert(value, name);
    }
  }
  if !refusals.is_empty() {
    return Err(refusals);
  }
  gone.extend(taken.into_keys());
  Ok(Places {
    numbers: gone.into_iter().collect(),
  })
}
