//! Three-state field presence (`vitrina::Presence`).
//!
//! [`Presence`] stands at an input field with the label `presence(..)` and nowhere else. It has no
//! [`Shape`](crate::shape::Shape), [`OwnedShape`](crate::shape::OwnedShape) or
//! [`Encodable`](crate::shape::Encodable) impl of its own, so containers and generic messages
//! refuse it at compile time.

use vitrina::Presence;

use crate::{error::Edited, shape::Keep};

impl<S, R: Keep<S>> Keep<S> for Presence<R> {
  #[inline]
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    match self {
      Presence::Absent | Presence::Null => Ok(()),
      Presence::Value(value) => value.keep(sel),
    }
  }
}
