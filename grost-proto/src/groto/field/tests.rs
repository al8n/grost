use super::*;
use crate::{
  codec::Whole,
  context::Common,
  groto::{
    Context, MAX_TAG,
    encoding::{Fixed32, Varint},
  },
  marker::{BytesMarker, ListMarker, NullMarker, ScalarMarker, StringMarker},
};

#[test]
fn heads() {
  const SIXTEEN: Head = Head::field::<ScalarMarker<u32, Varint>>(16);
  const NULL: Head = Head::null_element(4);
  const LAST: Head = Head::field::<StringMarker>(MAX_TAG);
  const LIST: Head = Head::field::<ListMarker<StringMarker>>(1);
  assert_eq!(SIXTEEN.as_bytes(), [0x80, 0x01]);
  assert_eq!(NULL.as_bytes(), [0x27, 0x02, 0x00]);
  assert_eq!(LAST.as_bytes(), [0xfa, 0xff, 0xff, 0xff, 0x0f]);
  assert_eq!(LIST.as_bytes(), [0x0b]);

  assert_eq!(SIXTEEN.identifier(), 0x80);
  assert_eq!(NULL.identifier(), identifier(4, WireType::Extended));
  assert_eq!(
    LAST.identifier(),
    identifier(MAX_TAG, WireType::LengthDelimited)
  );
  assert_eq!(LIST.identifier(), 0x0b);
}

/// A null has no record, and neither has a field without a value.
#[test]
fn a_field_with_one_value() {
  type Number = NullMarker<ScalarMarker<u32, Varint>>;
  const ID: Head = Head::field::<Number>(16);
  let context = Context::default();
  for (value, bytes) in [
    (Some(&Some(300_u32)), &[0x80, 0x01, 0xac, 0x02][..]),
    (Some(&None), &[]),
    (None, &[]),
  ] {
    let len = len::<Number, _, _>(&ID, value, &Whole, &mut SizeCx::new(&context));
    assert_eq!(len, bytes.len());
    let mut memory = [0; 8];
    let mut out = Out::new(&mut memory);
    put::<Number, _, _>(&ID, value, &Whole, &mut out, &mut WriteCx::new(&context)).unwrap();
    assert_eq!(out.finish(), bytes);
  }
}

/// What `form` says of a record of each wire type, by the number of the type, and of an extended one
/// with the codes 1, 2 and 3.
fn forms(form: impl Fn(Key) -> Option<Form>) -> ([Option<Form>; 7], [Option<Form>; 3]) {
  let tag = 3 << 3;
  (
    core::array::from_fn(|wire_type| form(Key::new(tag | wire_type as u32, 0))),
    [1, 2, 3].map(|code| form(Key::new(tag | 7, code))),
  )
}

/// Each wire type of `known` has its form, and every other one has none.
#[track_caller]
fn is(form: impl Fn(Key) -> Option<Form>, known: &[(WireType, Form)]) {
  let mut expected = [None; 7];
  for (wire_type, form) in known {
    expected[*wire_type as usize] = Some(*form);
  }
  let (plain, extended) = forms(form);
  assert_eq!(plain, expected);
  assert_eq!(extended, [None, Some(Form::NullElement), None]);
}

#[test]
fn what_a_record_is() {
  use Form::{Element, Packed, Value};
  use WireType::{LengthDelimited, Varint as Number};

  is(value_form::<u32>, &[(Number, Value)]);
  is(value_form::<str>, &[(LengthDelimited, Value)]);
  is(
    value_form::<&[&str]>,
    &[(WireType::Packed, Value), (LengthDelimited, Element)],
  );
  is(leaf_form::<BytesMarker>, &[(LengthDelimited, Value)]);

  let texts = [(WireType::Packed, Packed), (LengthDelimited, Element)];
  is(list_form::<StringMarker>, &texts);
  is(list_form::<ListMarker<ScalarMarker<u32, Fixed32>>>, &texts);
  is(map_form, &texts);
  is(
    list_form::<NullMarker<ScalarMarker<u32, Varint>>>,
    &[(WireType::Packed, Packed), (Number, Element)],
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn what_a_record_is_to_a_container() {
  use Form::{Element, Value};
  use WireType::{LengthDelimited, Packed, Varint as Number};
  use std::{
    boxed::Box,
    collections::{BTreeMap, BTreeSet},
    string::String,
    vec::Vec,
  };

  let texts = [(Packed, Value), (LengthDelimited, Element)];
  is(value_form::<Vec<String>>, &texts);
  is(value_form::<Option<Vec<String>>>, &texts);
  is(value_form::<Box<Vec<String>>>, &texts);
  is(value_form::<&Option<Box<Vec<String>>>>, &texts);
  is(value_form::<Vec<Vec<u32>>>, &texts);
  is(value_form::<Vec<BTreeMap<u32, u32>>>, &texts);
  is(value_form::<BTreeMap<String, Option<u32>>>, &texts);
  is(
    value_form::<BTreeSet<u32>>,
    &[(Packed, Value), (Number, Element)],
  );
}

#[test]
fn what_stands_under_one_value() {
  assert_eq!(one_value(Form::Value, 7), Ok(()));
  for (form, kind) in [
    (Form::NullElement, DecodeErrorKind::UnexpectedNullElement),
    (Form::Element, DecodeErrorKind::UnexpectedElement),
    (Form::Packed, DecodeErrorKind::UnexpectedElement),
  ] {
    assert_eq!(one_value(form, 7), Err(DecodeError::new(kind, 7)));
  }
}

#[test]
fn a_field_that_comes_twice() {
  for (policy, second) in [
    (
      DuplicateFieldPolicy::Refuse,
      Err(DecodeError::new(DecodeErrorKind::DuplicateField, 9)),
    ),
    (DuplicateFieldPolicy::LastWins, Ok(())),
    (DuplicateFieldPolicy::ProtobufMerge, Ok(())),
  ] {
    let context = Context::default().with_common(Common::default().with_duplicates(policy));
    let cx = DecodeCx::new(&context);
    let mut seen = Seen::<2>::new();
    for place in [0, 63, 64, 127] {
      assert_eq!(seen.once(place, 5, &cx), Ok(()));
    }
    for place in [0, 63, 64, 127] {
      assert_eq!(seen.once(place, 9, &cx), second);
      assert_eq!(seen.once_or_merged(place, 9, true, &cx), second);
      // A shape that cannot merge refuses where it would have to.
      let refused = Err(DecodeError::new(DecodeErrorKind::DuplicateField, 9));
      let without = match policy {
        DuplicateFieldPolicy::LastWins => Ok(()),
        _ => refused,
      };
      assert_eq!(seen.once_or_merged(place, 9, false, &cx), without);
    }
    assert_eq!(seen.once(1, 9, &cx), Ok(()));
    assert_eq!(seen.once_or_merged(2, 9, false, &cx), Ok(()));
  }
}
