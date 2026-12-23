//! One function for each operation, which no caller takes in, so that its instructions can be
//! counted: over a set of places, and over one `bool` for each field.
use crate::Places;

#[inline(never)]
pub fn bits_5_has(set: &Places<1>, place: u32) -> bool {
  set.has(place)
}
#[inline(never)]
pub fn bits_5_second(set: &Places<1>) -> bool {
  set.has(1)
}
#[inline(never)]
pub fn bits_5_merge(a: &mut Places<1>, b: &Places<1>) {
  *a = a.or(*b)
}
#[inline(never)]
pub fn bits_5_nothing(set: &Places<1>) -> bool {
  set.is_nothing()
}
#[inline(never)]
pub fn bits_5_everything(set: &Places<1>) -> bool {
  set.is_everything()
}
#[inline(never)]
pub fn bits_130_has(set: &Places<17>, place: u32) -> bool {
  set.has(place)
}
#[inline(never)]
pub fn bits_130_second(set: &Places<17>) -> bool {
  set.has(1)
}
#[inline(never)]
pub fn bits_130_merge(a: &mut Places<17>, b: &Places<17>) {
  *a = a.or(*b)
}
#[inline(never)]
pub fn bits_130_nothing(set: &Places<17>) -> bool {
  set.is_nothing()
}
#[inline(never)]
pub fn bits_130_everything(set: &Places<17>) -> bool {
  set.is_everything()
}

fn merge<const N: usize>(a: &mut [bool; N], b: &[bool; N]) {
  a.iter_mut().zip(b).for_each(|(a, b)| *a |= *b)
}
#[inline(never)]
pub fn bools_5_has(set: &[bool; 5], place: u32) -> bool {
  set[place as usize]
}
#[inline(never)]
pub fn bools_5_second(set: &[bool; 5]) -> bool {
  set[1]
}
#[inline(never)]
pub fn bools_5_merge(a: &mut [bool; 5], b: &[bool; 5]) {
  merge(a, b)
}
#[inline(never)]
pub fn bools_5_nothing(set: &[bool; 5]) -> bool {
  !set.iter().any(|wanted| *wanted)
}
#[inline(never)]
pub fn bools_5_everything(set: &[bool; 5]) -> bool {
  set.iter().all(|wanted| *wanted)
}
#[inline(never)]
pub fn bools_130_has(set: &[bool; 130], place: u32) -> bool {
  set[place as usize]
}
#[inline(never)]
pub fn bools_130_second(set: &[bool; 130]) -> bool {
  set[1]
}
#[inline(never)]
pub fn bools_130_merge(a: &mut [bool; 130], b: &[bool; 130]) {
  merge(a, b)
}
#[inline(never)]
pub fn bools_130_nothing(set: &[bool; 130]) -> bool {
  !set.iter().any(|wanted| *wanted)
}
#[inline(never)]
pub fn bools_130_everything(set: &[bool; 130]) -> bool {
  set.iter().all(|wanted| *wanted)
}
