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

type Number = ScalarMarker<u32, Varint>;

/// Reads a body whose tag 1 is a number, at the place 70.
fn number(
  body: &[u8],
  first: Option<u32>,
  policy: DuplicateFieldPolicy,
) -> Result<Option<u32>, DecodeError> {
  let context = Context::default().with_common(Common::default().with_duplicates(policy));
  let mut slot = first;
  read_fields::<2, _, _>(
    &mut Reader::new(body),
    &mut DecodeCx::new(&context),
    |key| {
      leaf_form::<Number>(key)
        .filter(|_| key.tag() == 1)
        .map(|form| (At::<70>, form))
    },
    |_, record| record.value::<Number, _>(&mut slot),
  )
  .map(|()| slot)
}

/// The slot says whether a record came, be it in this body or in an earlier one.
#[test]
fn a_field_that_comes_twice() {
  let twice = [0x08, 1, 0x10, 9, 0x08, 2];
  let refused = |at| Err(DecodeError::new(DecodeErrorKind::DuplicateField, at));
  for (policy, second, other_body) in [
    (DuplicateFieldPolicy::Refuse, refused(4), refused(0)),
    (DuplicateFieldPolicy::LastWins, Ok(Some(2)), Ok(Some(2))),
    (
      DuplicateFieldPolicy::ProtobufMerge,
      Ok(Some(2)),
      Ok(Some(2)),
    ),
  ] {
    assert_eq!(number(&twice, None, policy), second);
    assert_eq!(number(&twice[..2], None, policy), Ok(Some(1)));
    assert_eq!(number(&twice[4..], Some(1), policy), other_body);
    assert_eq!(number(&twice[2..4], Some(1), policy), Ok(Some(1)));
  }
}

/// A field that nobody wants is passed over by whoever reads it, too. Its frame is looked at.
#[test]
fn a_field_that_is_not_wanted() {
  let read = |body: &[u8]| {
    let mut slot = None::<u32>;
    read_fields::<1, _, _>(
      &mut Reader::new(body),
      &mut DecodeCx::new(&Context::default()),
      |key| leaf_form::<Number>(key).map(|form| (At::<0>, form)),
      |_, record| record.value_through::<Number, _>(&mut slot, Want::None),
    )
    .map(|()| slot)
  };
  let skip = |body: &[u8]| {
    read_fields::<1, _, _>(
      &mut Reader::new(body),
      &mut DecodeCx::new(&Context::default()),
      |key| leaf_form::<Number>(key).map(|form| (At::<0>, form)),
      |_, record| record.skip(),
    )
  };
  assert_eq!(read(&[0x08, 1, 0x08, 2]), Ok(None));
  assert_eq!(skip(&[0x08, 1, 0x08, 2]), Ok(()));
  let overlong = DecodeError::new(DecodeErrorKind::OverlongVarint, 1);
  assert_eq!(read(&[0x08, 0x81, 0x00]), Err(overlong));
  assert_eq!(skip(&[0x08, 0x81, 0x00]), Err(overlong));
}

/// The tags of a message with three places, the second of them reserved.
#[test]
fn null_elements() {
  let field = |body: &[u8]| {
    let key = Reader::new(body).key().unwrap().unwrap();
    null_element(key, &[1, 2, 16], |place| (place != 1).then_some(place))
  };
  assert_eq!(field(&[0x0f, 2, 0]), Some((0, Form::NullElement)));
  assert_eq!(field(&[0x87, 0x01, 2, 0]), Some((2, Form::NullElement)));
  // Of the reserved tag, of one that is unknown, with another code, and no extended record.
  for body in [&[0x17, 2, 0][..], &[0x1f, 2, 0], &[0x0f, 1, 0], &[0x08, 2]] {
    assert_eq!(field(body), None);
  }
}

/// What a record says of where it stands.
#[test]
fn where_a_record_stands() {
  let message = [0x08, 9, 0x18, 1, 0x18, 2];
  let record = Record::new(&message, 4, 0x18, false);
  assert_eq!(record.stretch(), &message[4..]);
  assert_eq!(record.since(&message[2..4]), Some(&message[2..]));
  assert_eq!(record.since(&message), Some(&message[..]));
  // Of another message, and in front of this one.
  assert_eq!(record.since(&[0x18, 1]), None);
  let record = Record::new(&message[2..4], 0, 0x18, false);
  assert_eq!(record.since(&message[..2]), None);
  assert_eq!(record.since(&message[2..]), None);
}
