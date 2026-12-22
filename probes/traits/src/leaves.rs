//! What a leaf is under every flavor. No flavor is named here.
use crate::grost::*;

macro_rules! leaf { ($($ty:ty),*) => {$(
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
  impl Keep<bool> for $ty { fn keep(&mut self, _: &bool) {} }
)*} }
leaf!(u32, String);
impl Keep<bool> for &str {
  fn keep(&mut self, _: &bool) {}
}
impl<F: Flavor> IntoOwnedShape<F, u32> for u32 {
  fn to_owned_shape(&self, _: &mut DecodeCx<'_, F>) -> Result<u32, DecodeError> {
    Ok(*self)
  }
}
