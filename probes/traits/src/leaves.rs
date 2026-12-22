//! What a leaf is under every flavor. No flavor is named here.
use crate::grost::*;

macro_rules! whole_leaf { ($($ty:ty),*) => {$(
  impl Selectable for $ty {
    type Selector = bool;
    type Null = Never;
    type Partial = Self;
    type PartialValue = Self;
    fn absent() -> Option<Self> { None }
    fn into_partial(self) -> Self { self }
    fn into_partial_value(self) -> Option<Self> { Some(self) }
    fn complete(partial: Self) -> Result<Self, Incomplete> { Ok(partial) }
    fn complete_value(partial: Self) -> Result<Self, Incomplete> { Ok(partial) }
  }
  impl Keep<bool> for $ty { fn keep(&mut self, _: &bool) -> Result<(), Edited> { Ok(()) } }
)*} }
whole_leaf!(u32, f32, String);
impl Keep<bool> for &str {
  fn keep(&mut self, _: &bool) -> Result<(), Edited> {
    Ok(())
  }
}
// Whether a leaf may be a key is a fact of the scalar and not of its encoding, so an encoding that
// another crate brings needs nothing more. A float has no impl.
impl<W> KeyMarker for ScalarMarker<u32, W> {}
impl KeyMarker for StringMarker {}
macro_rules! copied { ($($ty:ty),*) => {$(
  impl<F: Flavor> IntoOwnedShape<F, $ty> for $ty {
    fn to_owned_shape(&self, _: &mut DecodeCx<'_, F>) -> Result<$ty, DecodeError> { Ok(*self) }
  }
)*} }
copied!(u32, f32);
