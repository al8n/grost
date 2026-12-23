use std::vec::Vec;

use super::*;
use crate::{
  context::Common,
  groto::{Context, Groto, Reader},
  limits::Limits,
  marker::NullMarker,
  shape::Encodable,
};

type Element = <u32 as Encodable<Groto>>::Element;
type Nullable = NullMarker<Element>;

fn within(memory: usize) -> Context {
  let limits = Limits::DEFAULT.with_element_memory(memory);
  Context::default().with_common(Common::default().with_limits(limits))
}

/// Reads into `list` as a flavor does that does not know how many elements will come. `f` gets the
/// sink, a reader of 7, 8 and 9, and room for three elements.
fn uncounted(
  f: impl for<'de> FnOnce(&mut dyn Elements<'de, Groto>, &mut Reader<'de>, &mut DecodeCx<'_, Groto>),
) -> Vec<Option<u32>> {
  let context = within(3 * size_of::<Option<u32>>());
  let mut cx = DecodeCx::new(&context);
  let mut list = Vec::new();
  let mut sink = Each::new(
    <Option<u32> as Decode<'_, Groto, Nullable>>::null,
    <Option<u32> as Decode<'_, Groto, Nullable>>::decode,
    &mut list,
  );
  let mut r = Reader::new(&[7, 0, 0, 0, 8, 0, 0, 0, 9, 0, 0, 0]);
  Elements::<Groto>::begin(&mut sink, None, 0, &mut cx).unwrap();
  f(&mut sink, &mut r, &mut cx);
  list
}

/// Each element is charged when it comes, a null too.
#[test]
fn a_count_that_nobody_knows() {
  let limit = |at| Err(DecodeError::new(DecodeErrorKind::MemoryLimit, at));
  let nulls = uncounted(|sink, _, cx| {
    for at in 1..=3 {
      sink.null(at, cx).unwrap();
    }
    assert_eq!(sink.null(4, cx), limit(4));
  });
  assert_eq!(nulls, [None; 3]);

  let mixed = uncounted(|sink, r, cx| {
    sink.value(r, cx).unwrap();
    sink.null(4, cx).unwrap();
    sink.value(r, cx).unwrap();
    assert_eq!(sink.value(r, cx), limit(8));
  });
  assert_eq!(mixed, [Some(7), None, Some(8)]);
}

/// A null is refused before it is charged, where the elements have none.
#[test]
fn a_null_that_the_elements_do_not_have() {
  let context = within(0);
  let mut cx = DecodeCx::<Groto>::new(&context);
  let mut list = Vec::new();
  let mut sink = Each::new(
    <u32 as Decode<'_, Groto, Element>>::null,
    <u32 as Decode<'_, Groto, Element>>::decode,
    &mut list,
  );
  Elements::<Groto>::begin(&mut sink, None, 0, &mut cx).unwrap();
  assert_eq!(
    Elements::<Groto>::null(&mut sink, 1, &mut cx),
    Err(DecodeError::new(DecodeErrorKind::UnexpectedNullElement, 1))
  );
}
