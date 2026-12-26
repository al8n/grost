//! To let go of a part of what was read, and to complete a part to the whole.

use vitrina::Presence;

use crate::{
  error::{CompleteError, Edited, Incomplete, NotNarrowed, NotNarrowedKind},
  limits::{Budget, Limits},
  selector::{Selector, Want},
  shape::{Complete, Keep, Never, Selectable},
};

/// Lets go of what `want` leaves out of one field of a partial shape.
///
/// # Errors
///
/// As for [`Keep::keep`].
#[doc(hidden)]
pub fn keep_field<V: Keep<S>, S: Selector>(
  field: &mut Option<V>,
  want: Want<'_, S>,
) -> Result<(), Edited> {
  match (want, field) {
    (Want::None, field) => {
      *field = None;
      Ok(())
    }
    (Want::Part(part), Some(value)) => value.keep(part),
    (Want::All, _) | (Want::Part(_), None) => Ok(()),
  }
}

/// Lets go of a value that has no parts, where `want` does not want it. It is for a value under a label,
/// whose type has no [`Keep`].
#[doc(hidden)]
pub fn keep_leaf<V>(field: &mut Option<V>, want: Want<'_, ()>) {
  if want == Want::None {
    *field = None;
  }
}

/// Lets go of what `want` leaves out of one [`Presence`] field of a partial shape.
///
/// Where `want` is nothing, the field becomes [`Presence::Absent`], even if it held
/// [`Presence::Null`].
///
/// # Errors
///
/// As for [`Keep::keep`].
#[doc(hidden)]
pub fn keep_presence<V: Keep<S>, S: Selector>(
  field: &mut Presence<V>,
  want: Want<'_, S>,
) -> Result<(), Edited> {
  match want {
    Want::None => {
      *field = Presence::Absent;
      Ok(())
    }
    Want::All => Ok(()),
    Want::Part(part) => field.keep(part),
  }
}

/// Lets go of a [`Presence`] value that has no parts, where `want` does not want it.
#[doc(hidden)]
pub fn keep_presence_leaf<V>(field: &mut Presence<V>, want: Want<'_, ()>) {
  if want == Want::None {
    *field = Presence::Absent;
  }
}

/// One field of a message that is completed: what is there, or what a missing one stands for. `name`
/// says which field it is, such as `User.admin`, where the value is incomplete without it.
///
/// # Errors
///
/// [`Incomplete`] with `name` when the field is missing and may not be null, and those of
/// [`Complete::complete_value`] and [`Complete::absent`].
#[doc(hidden)]
pub fn complete_field<T: Complete<A>, A>(
  field: Option<T::PartialValue>,
  name: &'static str,
  budget: &mut Budget<A>,
) -> Result<T, CompleteError> {
  match field {
    Some(value) => T::complete_value(value, budget),
    None => T::absent(budget)?.ok_or(Incomplete::new(name).into()),
  }
}

/// Converts a [`Presence`] field of a whole message into its partial form.
///
/// `T` has no null of its own (`Selectable<Null = Never>`).
///
/// # Errors
///
/// As for [`Complete::into_partial_value`].
#[doc(hidden)]
pub fn into_partial_presence<T: Complete<A> + Selectable<Null = Never>, A>(
  field: Presence<T>,
  budget: &mut Budget<A>,
) -> Result<Presence<T::PartialValue>, CompleteError> {
  match field {
    Presence::Absent => Ok(Presence::Absent),
    Presence::Null => Ok(Presence::Null),
    Presence::Value(value) => match T::into_partial_value(value, budget)? {
      Some(partial) => Ok(Presence::Value(partial)),
      None => Ok(Presence::Absent),
    },
  }
}

/// Completes a [`Presence`] field of a partial message.
///
/// `T` has no null of its own (`Selectable<Null = Never>`).
///
/// # Errors
///
/// As for [`Complete::complete_value`].
#[doc(hidden)]
pub fn complete_presence<T: Complete<A> + Selectable<Null = Never>, A>(
  field: Presence<T::PartialValue>,
  budget: &mut Budget<A>,
) -> Result<Presence<T>, CompleteError> {
  match field {
    Presence::Absent => Ok(Presence::Absent),
    Presence::Null => Ok(Presence::Null),
    Presence::Value(value) => T::complete_value(value, budget).map(Presence::Value),
  }
}

/// A whole value as a part of it. It has no limit: the whole is there already, and by how much a part
/// of it can be larger is a matter of the two types.
///
/// # Errors
///
/// Those of [`Complete::into_partial`].
#[doc(hidden)]
pub fn into_part<T: Complete>(whole: T) -> Result<T::Partial, CompleteError> {
  whole.into_partial(&mut Budget::new(
    Limits::DEFAULT.with_element_memory(usize::MAX),
  ))
}

/// A whole value as a part of it, with `alloc` as the budget's allocator.
///
/// # Errors
///
/// Those of [`Complete::into_partial`].
#[doc(hidden)]
pub fn into_part_in<T: Complete<A>, A>(whole: T, alloc: A) -> Result<T::Partial, CompleteError> {
  whole.into_partial(&mut Budget::new_in(
    Limits::DEFAULT.with_element_memory(usize::MAX),
    alloc,
  ))
}

/// Completes a partial shape under the default limits with `alloc`.
///
/// # Errors
///
/// Those of [`Complete::complete`].
#[doc(hidden)]
pub fn complete_part_in<T: Complete<A>, A>(part: T::Partial, alloc: A) -> Result<T, CompleteError> {
  T::complete(part, &mut Budget::new_in(Limits::DEFAULT, alloc))
}

/// Lets go of what `want` does not want. `had` is what the shape was read through, because a shape
/// does not hold it.
///
/// # Errors
///
/// [`NotNarrowed`], which gives the shape back:
/// - [`MoreWanted`](NotNarrowedKind::MoreWanted) when `want` asks for more than `had`. What it asks for
///   besides is not there, and nothing would say so;
/// - [`Edited`](NotNarrowedKind::Edited) for a borrowed message that was changed after it was read.
pub fn narrow<T: Keep<S>, S: Selector>(
  mut shape: T,
  had: &S,
  want: &S,
) -> Result<T, NotNarrowed<T>> {
  if !want.is_subset_of(had) {
    return Err(NotNarrowed::new(shape, NotNarrowedKind::MoreWanted));
  }
  match shape.keep(want) {
    Ok(()) => Ok(shape),
    Err(edited) => Err(NotNarrowed::new(shape, edited.into())),
  }
}

#[cfg(test)]
mod tests;
