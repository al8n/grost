//! To let go of a part of what was read, and to complete a part to the whole.

use crate::{
  error::{CompleteError, Edited, Incomplete, NotNarrowed, NotNarrowedKind},
  limits::Budget,
  selector::{Selector, Want},
  shape::{Keep, OwnedShape},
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

/// One field of a message that is completed: what is there, or what a missing one stands for. `name`
/// says which field it is, such as `User.admin`, where the value is incomplete without it.
///
/// # Errors
///
/// [`Incomplete`] with `name` when the field is missing and may not be null, and those of
/// [`OwnedShape::complete_value`] and [`OwnedShape::absent`].
#[doc(hidden)]
pub fn complete_field<T: OwnedShape>(
  field: Option<T::PartialValue>,
  name: &'static str,
  budget: &mut Budget,
) -> Result<T, CompleteError> {
  match field {
    Some(value) => T::complete_value(value, budget),
    None => T::absent(budget)?.ok_or(Incomplete::new(name).into()),
  }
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
