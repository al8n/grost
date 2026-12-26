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
  const CLEAR: Head = Head::null(7);
  const NULL: Head = Head::null_element(4);
  const LAST: Head = Head::field::<StringMarker>(MAX_TAG);
  const LIST: Head = Head::field::<ListMarker<StringMarker>>(1);
  assert_eq!(SIXTEEN.as_bytes(), [0x80, 0x01]);
  assert_eq!(CLEAR.as_bytes(), [0x3f, 0x01, 0x00]);
  assert_eq!(Head::null(2).as_bytes(), [0x17, 0x01, 0x00]);
  assert_eq!(Head::null(3).as_bytes(), [0x1f, 0x01, 0x00]);
  assert_eq!(NULL.as_bytes(), [0x27, 0x02, 0x00]);
  assert_eq!(LAST.as_bytes(), [0xfa, 0xff, 0xff, 0xff, 0x0f]);
  assert_eq!(LIST.as_bytes(), [0x0b]);

  assert_eq!(SIXTEEN.identifier(), 0x80);
  assert_eq!(CLEAR.identifier(), identifier(7, WireType::Extended));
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
    (Form::Null, DecodeErrorKind::UnexpectedNull),
    (Form::NullElement, DecodeErrorKind::UnexpectedNullElement),
    (Form::Element, DecodeErrorKind::UnexpectedElement),
    (Form::Packed, DecodeErrorKind::UnexpectedElement),
  ] {
    assert_eq!(one_value(form, 7), Err(DecodeError::new(kind, 7)));
  }
}

#[test]
fn with_null_adds_clear_form() {
  let tag = 3 << 3;
  let clear = Key::new(tag | 7, NULL);
  let null_elem = Key::new(tag | 7, NULL_ELEMENT);
  let other_ext = Key::new(tag | 7, 3);
  let val = Key::new(tag | WireType::Varint as u32, 0);
  assert_eq!(value_form::<u32>(clear), None);
  assert_eq!(with_null(clear, value_form::<u32>(clear)), Some(Form::Null));
  assert_eq!(
    with_null(null_elem, value_form::<u32>(null_elem)),
    Some(Form::NullElement)
  );
  assert_eq!(with_null(other_ext, value_form::<u32>(other_ext)), None);
  assert_eq!(with_null(val, value_form::<u32>(val)), Some(Form::Value));
}

#[test]
fn presence_scalar_core_only() {
  const HEAD: Head = Head::field::<Number>(3);
  const CLEAR: Head = Head::null(3);
  let context = Context::default();

  // Absent writes nothing, Null writes `1f 01 00`, Value(1) writes `18 01`.
  for (value, bytes) in [
    (Presence::Absent, &[][..]),
    (Presence::Null, &[0x1f, 0x01, 0x00][..]),
    (Presence::Value(&1_u32), &[0x18, 0x01][..]),
  ] {
    let len =
      len_presence::<Number, _, _>(&HEAD, &CLEAR, value, &Whole, &mut SizeCx::new(&context));
    assert_eq!(len, bytes.len());
    let mut memory = [0; 8];
    let mut out = Out::new(&mut memory);
    put_presence::<Number, _, _>(
      &HEAD,
      &CLEAR,
      value,
      &Whole,
      &mut out,
      &mut WriteCx::new(&context),
    )
    .unwrap();
    assert_eq!(out.finish(), bytes);
  }

  let read = |body: &[u8], first: Presence<u32>, policy: DuplicateFieldPolicy| {
    let ctx = Context::default().with_common(Common::default().with_duplicates(policy));
    let mut slot = first;
    read_fields::<1, _, _>(
      &mut Reader::new(body),
      &mut DecodeCx::new(&ctx),
      |key| {
        (key.tag() == 3)
          .then(|| with_null(key, leaf_form::<Number>(key)))
          .flatten()
          .map(|form| (At::<0>, form))
      },
      |_, record| record.presence_value::<Number, _>(&mut slot),
    )
    .map(|()| slot)
  };

  for policy in [
    DuplicateFieldPolicy::Refuse,
    DuplicateFieldPolicy::LastWins,
    DuplicateFieldPolicy::ProtobufMerge,
  ] {
    assert_eq!(read(&[], Presence::Absent, policy), Ok(Presence::Absent));
    assert_eq!(
      read(&[0x1f, 0x01, 0x00], Presence::Absent, policy),
      Ok(Presence::Null)
    );
    assert_eq!(
      read(&[0x18, 0x01], Presence::Absent, policy),
      Ok(Presence::Value(1))
    );
    // `Null` with a non-zero length is refused with `InvalidExtension` at the length byte.
    assert_eq!(
      read(&[0x1f, 0x01, 0x01, 0x00], Presence::Absent, policy),
      Err(DecodeError::new(DecodeErrorKind::InvalidExtension, 2))
    );
  }

  // Cleared then given a value: `DuplicateField` under `Refuse`, starts again under the others.
  let clear_then_val = [0x1f, 0x01, 0x00, 0x18, 0x01];
  assert_eq!(
    read(
      &clear_then_val,
      Presence::Absent,
      DuplicateFieldPolicy::Refuse
    ),
    Err(DecodeError::new(DecodeErrorKind::DuplicateField, 3))
  );
  assert_eq!(
    read(
      &clear_then_val,
      Presence::Absent,
      DuplicateFieldPolicy::LastWins
    ),
    Ok(Presence::Value(1))
  );
  assert_eq!(
    read(
      &clear_then_val,
      Presence::Absent,
      DuplicateFieldPolicy::ProtobufMerge,
    ),
    Ok(Presence::Value(1))
  );

  // Value then cleared: `DuplicateField` under `Refuse`, cleared under the others.
  let val_then_clear = [0x18, 0x01, 0x1f, 0x01, 0x00];
  assert_eq!(
    read(
      &val_then_clear,
      Presence::Absent,
      DuplicateFieldPolicy::Refuse
    ),
    Err(DecodeError::new(DecodeErrorKind::DuplicateField, 2))
  );
  assert_eq!(
    read(
      &val_then_clear,
      Presence::Absent,
      DuplicateFieldPolicy::LastWins
    ),
    Ok(Presence::Null)
  );
  assert_eq!(
    read(
      &val_then_clear,
      Presence::Absent,
      DuplicateFieldPolicy::ProtobufMerge,
    ),
    Ok(Presence::Null)
  );

  // Policy is checked before the frame of the second record.
  let val_then_bad_clear = [0x18, 0x01, 0x1f, 0x01, 0x01, 0x00];
  assert_eq!(
    read(
      &val_then_bad_clear,
      Presence::Absent,
      DuplicateFieldPolicy::Refuse
    ),
    Err(DecodeError::new(DecodeErrorKind::DuplicateField, 2))
  );
  assert_eq!(
    read(
      &val_then_bad_clear,
      Presence::Absent,
      DuplicateFieldPolicy::LastWins,
    ),
    Err(DecodeError::new(DecodeErrorKind::InvalidExtension, 4))
  );
  assert_eq!(
    read(
      &val_then_bad_clear,
      Presence::Absent,
      DuplicateFieldPolicy::ProtobufMerge,
    ),
    Err(DecodeError::new(DecodeErrorKind::InvalidExtension, 4))
  );

  // Cleared twice.
  let clear_twice = [0x1f, 0x01, 0x00, 0x1f, 0x01, 0x00];
  assert_eq!(
    read(&clear_twice, Presence::Absent, DuplicateFieldPolicy::Refuse),
    Err(DecodeError::new(DecodeErrorKind::DuplicateField, 3))
  );
  assert_eq!(
    read(
      &clear_twice,
      Presence::Absent,
      DuplicateFieldPolicy::LastWins
    ),
    Ok(Presence::Null)
  );
  assert_eq!(
    read(
      &clear_twice,
      Presence::Absent,
      DuplicateFieldPolicy::ProtobufMerge,
    ),
    Ok(Presence::Null)
  );

  // A `Null` record under a non-presence field that classifies it as `Form::Null` is `UnexpectedNull`.
  let mut non_null = None::<u32>;
  let err = read_fields::<1, _, _>(
    &mut Reader::new(&[0x1f, 0x01, 0x00]),
    &mut DecodeCx::new(&context),
    |key| {
      (key.tag() == 3)
        .then(|| with_null(key, leaf_form::<Number>(key)))
        .flatten()
        .map(|form| (At::<0>, form))
    },
    |_, record| record.value::<Number, _>(&mut non_null),
  );
  assert_eq!(
    err,
    Err(DecodeError::new(DecodeErrorKind::UnexpectedNull, 0))
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn presence_streamed_list_and_map() {
  use std::{collections::BTreeMap, vec, vec::Vec};

  type NullU32 = NullMarker<Number>;
  type PackedNullList = ListMarker<NullMarker<ScalarMarker<u32, Fixed32>>>;
  type PackedNonNullList = ListMarker<ScalarMarker<u32, Fixed32>>;
  const LIST_IDS: StreamIds = StreamIds::list::<NullU32>(7);
  const NON_NULL_IDS: StreamIds = StreamIds::list::<Number>(7);
  const MAP_IDS: StreamIds = StreamIds::map(5);

  let read_list = |body: &[u8], policy: DuplicateFieldPolicy| {
    let ctx = Context::default().with_common(Common::default().with_duplicates(policy));
    let mut slot = Presence::<Vec<Option<u32>>>::Absent;
    read_fields::<1, _, _>(
      &mut Reader::new(body),
      &mut DecodeCx::new(&ctx),
      |key| {
        (key.tag() == 7)
          .then(|| with_null(key, list_form::<NullU32>(key)))
          .flatten()
          .map(|form| (At::<0>, form))
      },
      |_, record| record.presence_list::<PackedNullList, NullU32, _, _>(&LIST_IDS, &mut slot),
    )
    .map(|()| slot)
  };

  // Tag 7 cleared (`3f 01 00`) vs streamed `[null]` (`3f 02 00`).
  assert_eq!(
    read_list(&[0x3f, 0x01, 0x00], DuplicateFieldPolicy::Refuse),
    Ok(Presence::Null)
  );
  assert_eq!(
    read_list(&[0x3f, 0x02, 0x00], DuplicateFieldPolicy::Refuse),
    Ok(Presence::Value(vec![None]))
  );
  // Empty packed list (`3b 01 00`) is distinct from `Absent` and `Null`.
  assert_eq!(
    read_list(&[0x3b, 0x01, 0x00], DuplicateFieldPolicy::Refuse),
    Ok(Presence::Value(vec![]))
  );

  // `Null` beside a streamed `NullElement` is `DuplicateField` under `Refuse`, and resets under the others.
  let clear_then_elem = [0x3f, 0x01, 0x00, 0x3f, 0x02, 0x00];
  assert_eq!(
    read_list(&clear_then_elem, DuplicateFieldPolicy::Refuse),
    Err(DecodeError::new(DecodeErrorKind::DuplicateField, 3))
  );
  assert_eq!(
    read_list(&clear_then_elem, DuplicateFieldPolicy::LastWins),
    Ok(Presence::Value(vec![None]))
  );
  assert_eq!(
    read_list(&clear_then_elem, DuplicateFieldPolicy::ProtobufMerge),
    Ok(Presence::Value(vec![None]))
  );

  // Stream element, then `Null`, then new stream element: starts fresh cleanly (`was_element` cleared).
  let elem_clear_elem = [0x3f, 0x02, 0x00, 0x3f, 0x01, 0x00, 0x38, 0x05];
  assert_eq!(
    read_list(&elem_clear_elem, DuplicateFieldPolicy::Refuse),
    Err(DecodeError::new(DecodeErrorKind::DuplicateField, 3))
  );
  assert_eq!(
    read_list(&elem_clear_elem, DuplicateFieldPolicy::LastWins),
    Ok(Presence::Value(vec![Some(5)]))
  );
  assert_eq!(
    read_list(&elem_clear_elem, DuplicateFieldPolicy::ProtobufMerge),
    Ok(Presence::Value(vec![Some(5)]))
  );

  // Packed `[1]`, then `Null`, then element `2` -> `[2]` under `LastWins` and `ProtobufMerge`.
  let packed_clear_elem = [
    0x3b, 0x05, 0x02, 0x01, 0x00, 0x00, 0x00, 0x3f, 0x01, 0x00, 0x38, 0x02,
  ];
  assert_eq!(
    read_list(&packed_clear_elem, DuplicateFieldPolicy::LastWins),
    Ok(Presence::Value(vec![Some(2)]))
  );
  assert_eq!(
    read_list(&packed_clear_elem, DuplicateFieldPolicy::ProtobufMerge),
    Ok(Presence::Value(vec![Some(2)]))
  );

  // Non-nullable element list: `Null` clears the list, `NullElement` is refused as `UnexpectedNullElement`.
  let read_non_null = |body: &[u8]| {
    let ctx = Context::default();
    let mut slot = Presence::<Vec<u32>>::Absent;
    read_fields::<1, _, _>(
      &mut Reader::new(body),
      &mut DecodeCx::new(&ctx),
      |key| {
        (key.tag() == 7)
          .then(|| with_null(key, list_form::<Number>(key)))
          .flatten()
          .map(|form| (At::<0>, form))
      },
      |_, record| record.presence_list::<PackedNonNullList, Number, _, _>(&NON_NULL_IDS, &mut slot),
    )
    .map(|()| slot)
  };
  assert_eq!(read_non_null(&[0x3f, 0x01, 0x00]), Ok(Presence::Null));
  assert_eq!(
    read_non_null(&[0x3f, 0x02, 0x00]),
    Err(DecodeError::new(DecodeErrorKind::UnexpectedNullElement, 0))
  );

  // A non-presence container that classifies `Form::Null` refuses it with `UnexpectedNull`.
  let mut plain_list = None::<Vec<u32>>;
  assert_eq!(
    read_fields::<1, _, _>(
      &mut Reader::new(&[0x3f, 0x01, 0x00]),
      &mut DecodeCx::new(&Context::default()),
      |key| {
        (key.tag() == 7)
          .then(|| with_null(key, list_form::<Number>(key)))
          .flatten()
          .map(|form| (At::<0>, form))
      },
      |_, record| record.list::<PackedNonNullList, Number, _, _>(&NON_NULL_IDS, &mut plain_list),
    ),
    Err(DecodeError::new(DecodeErrorKind::UnexpectedNull, 0))
  );

  // Presence map: cleared (`2f 01 00`) vs streamed entry (`2a 05 0a 01 61 10 01`).
  type MapM = crate::marker::MapMarker<StringMarker, ScalarMarker<u32, Fixed32>>;
  let read_map = |body: &[u8], policy: DuplicateFieldPolicy| {
    let ctx = Context::default().with_common(Common::default().with_duplicates(policy));
    let mut slot = Presence::<BTreeMap<packvec::Utf8Bytes, u32>>::Absent;
    read_fields::<1, _, _>(
      &mut Reader::new(body),
      &mut DecodeCx::new(&ctx),
      |key| {
        (key.tag() == 5)
          .then(|| with_null(key, map_form(key)))
          .flatten()
          .map(|form| (At::<0>, form))
      },
      |_, record| record.presence_map::<MapM, StringMarker, Number, _, _, _>(&MAP_IDS, &mut slot),
    )
    .map(|()| slot)
  };
  assert_eq!(
    read_map(&[0x2f, 0x01, 0x00], DuplicateFieldPolicy::Refuse),
    Ok(Presence::Null)
  );
  let mut expected = BTreeMap::new();
  expected.insert(packvec::Utf8Bytes::from("a"), 1);
  assert_eq!(
    read_map(
      &[0x2a, 0x05, 0x0a, 0x01, b'a', 0x10, 0x01],
      DuplicateFieldPolicy::Refuse,
    ),
    Ok(Presence::Value(expected.clone()))
  );
  assert_eq!(
    read_map(
      &[0x2f, 0x01, 0x00, 0x2a, 0x05, 0x0a, 0x01, b'a', 0x10, 0x01],
      DuplicateFieldPolicy::ProtobufMerge,
    ),
    Ok(Presence::Value(expected))
  );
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
