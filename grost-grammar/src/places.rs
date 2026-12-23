//! All the numbers of a type, the rules about them, and the place of each.
//!
//! A field, or a member of a union, has a place: the rank of its number among all the numbers that
//! the type has or once had. So a number that is gone is still counted.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
  entry::{Entry, Spanned},
  field::{Front, MAX_TAG, read_tag},
  item::{ItemKind, Repr, TypeOptions},
  refusal::{Refusal, RefusalKind},
};

/// What carries the numbers of a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Carrier {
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

/// What is written of a number.
#[derive(Debug, Clone)]
pub(crate) enum Number<S> {
  /// Nothing.
  Missing,
  /// Something that is no number of its kind, and has been refused where it was read.
  Refused,
  /// A number, whose range is still to be looked at.
  Given(Spanned<i64, S>),
}

/// A field, a member of a union or a value of an enum, as far as its number goes. A field that says
/// `skip` has none, and is left out.
#[derive(Debug, Clone)]
pub struct Numbered<S> {
  name: String,
  span: S,
  number: Number<S>,
  parameter: Option<Spanned<String, S>>,
}

impl<S: Clone> Numbered<S> {
  /// The one called `name`, at `span`. It has no number yet.
  pub fn new(name: impl Into<String>, span: S) -> Self {
    Self {
      name: name.into(),
      span,
      number: Number::Missing,
      parameter: None,
    }
  }

  /// With the tag among a field's own words. One that [`field()`](crate::field()) refuses counts as
  /// written, and is not refused again.
  pub fn with_words(mut self, words: &[Entry<S>]) -> Self {
    if let Some(entry) = words.iter().find(|entry| entry.word().value() == "tag") {
      self.number = match read_tag(entry) {
        Ok(tag) => Number::Given(Spanned::new(i64::from(*tag.value()), tag.span().clone())),
        Err(_) => Number::Refused,
      };
    }
    self
  }

  /// With a number from somewhere else, such as a file beside the schema, where its words give none.
  pub fn with_number(mut self, number: Spanned<i64, S>) -> Self {
    if matches!(self.number, Number::Missing) {
      self.number = Number::Given(number);
    }
    self
  }

  /// The same member, whose type is a bare type parameter. [`numbers`] refuses it, because a member
  /// is a message.
  pub fn with_parameter(mut self, parameter: Spanned<String, S>) -> Self {
    self.parameter = Some(parameter);
    self
  }

  /// With what a derive has read of a variant's number.
  pub(crate) fn with_read(mut self, number: Number<S>) -> Self {
    self.number = number;
    self
  }
}

/// Looks at all the numbers of one type, and gives the place of each. `options` is what
/// [`type_words`](crate::type_words) gave for the type, or
/// [`KeptField::args`](crate::KeptField::args) for the arguments of a field. After a refusal of the
/// words there are none to ask with.
///
/// It gives `None` for an enum, whose numbers have no places, and for a type with fields of which
/// none has a tag. A tag that [`field()`](crate::field()) refused is not looked at again, so the
/// places then leave it out.
///
/// # Errors
///
/// A number that is missing, out of range, there twice, or reserved. One at some fields and not at
/// others. A member that is a bare type parameter.
pub fn numbers<S: Clone>(
  options: &TypeOptions<S>,
  items: &[Numbered<S>],
) -> Result<Option<Places>, Vec<Refusal<S>>> {
  let mut refusals = Vec::new();
  let places = check(options, items, &mut refusals);
  if refusals.is_empty() {
    Ok(places)
  } else {
    Err(refusals)
  }
}

/// [`numbers`], adding its faults to `refusals`. No rule about a number stands anywhere else.
pub(crate) fn check<S: Clone>(
  options: &TypeOptions<S>,
  items: &[Numbered<S>],
  refusals: &mut Vec<Refusal<S>>,
) -> Option<Places> {
  let mut refuse = |kind: RefusalKind, span: &S| {
    refusals.push(Refusal::new(kind, span.clone()));
  };
  // An enum's numbers have no places.
  let carrier = match options.kind {
    ItemKind::Message | ItemKind::Interface => Some(Carrier::Fields),
    ItemKind::Union => Some(Carrier::Members),
    ItemKind::Enum => None,
  };
  let groto = options.flavors.groto();
  let rust = options.front == Front::Rust;
  let first = items
    .iter()
    .find(|one| !matches!(one.number, Number::Missing));

  for one in items {
    // After a refused `flavors` nobody knows which number is due.
    if matches!(one.number, Number::Missing) && !options.flavors_refused {
      if groto {
        let kind = if carrier == Some(Carrier::Fields) {
          RefusalKind::MissingTag(one.name.clone(), rust)
        } else {
          RefusalKind::MissingNumber(one.name.clone(), rust)
        };
        refuse(kind, &one.span);
      } else if let (Some(carrier), Some(first)) = (carrier, first) {
        let kind = RefusalKind::SomeWithout {
          carrier,
          without: one.name.clone(),
          with: first.name.clone(),
        };
        refuse(kind, &one.span);
      }
    }
    if carrier == Some(Carrier::Members)
      && let Some(parameter) = &one.parameter
    {
      let kind = RefusalKind::ParameterMember(parameter.value().clone(), rust);
      refuse(kind, parameter.span());
    }
  }
  if let Some(carrier) = carrier
    && !groto
    && !items.is_empty()
    && first.is_none()
    && let Some(word) = &options.reserved_at
  {
    refuse(RefusalKind::ReservedWithoutTags(carrier), word);
  }

  let given: Vec<(&str, &Spanned<i64, S>)> = items
    .iter()
    .filter_map(|one| match &one.number {
      Number::Given(number) => Some((one.name.as_str(), number)),
      _ => None,
    })
    .collect();
  // `None` where `repr` was refused: the range is then left alone.
  let repr = options.repr_of_numbers();
  let gone: BTreeSet<i64> = options
    .reserved
    .iter()
    .map(|number| i64::from(*number.value()))
    .collect();
  let mut taken: BTreeMap<i64, &str> = BTreeMap::new();
  for &(name, number) in &given {
    let value = *number.value();
    let wrong = match carrier {
      Some(carrier) => carrier.out_of_range(value.into()),
      None => repr
        .filter(|repr| !repr.range().contains(&value))
        .map(|repr| RefusalKind::EnumNumberRange {
          name: options.name.clone(),
          repr,
          holders: Repr::holding(given.iter().map(|(_, number)| *number.value())),
        }),
    };
    if let Some(kind) = wrong {
      refuse(kind, number.span());
    } else if let Some(carrier) = carrier
      && gone.contains(&value)
      && let Ok(value) = u32::try_from(value)
    {
      refuse(RefusalKind::Reserved(value, carrier), number.span());
    } else if let Some(&owner) = taken.get(&value) {
      let owner = owner.to_owned();
      let kind = match (carrier, u32::try_from(value)) {
        (Some(Carrier::Fields), Ok(tag)) => RefusalKind::TagTaken(tag, owner),
        _ => RefusalKind::NumberTaken(value, owner),
      };
      refuse(kind, number.span());
    } else {
      taken.insert(value, name);
    }
  }

  carrier?;
  if !items.is_empty() && first.is_none() {
    return None;
  }
  let mut all = gone;
  all.extend(taken.into_keys());
  Some(Places {
    numbers: all
      .into_iter()
      .filter_map(|number| u32::try_from(number).ok())
      .collect(),
  })
}
