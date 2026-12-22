use super::*;

#[test]
fn identifiers() {
  for (tag, wire_type, expected) in [
    (1, WireType::Varint, 8),
    (2, WireType::LengthDelimited, 18),
    (16, WireType::Varint, 128),
    (MAX_TAG, WireType::Extended, u32::MAX),
  ] {
    let number = identifier(tag, wire_type);
    assert_eq!(number, expected);
    let key = Key::new(number, 0);
    assert_eq!(key.identifier(), number);
    assert_eq!((key.tag(), key.wire_type()), (tag, wire_type));
  }
}

#[test]
fn every_wire_type_has_its_number() {
  for (number, wire_type) in [
    (0, WireType::Varint),
    (1, WireType::Fixed64),
    (2, WireType::LengthDelimited),
    (3, WireType::Packed),
    (4, WireType::Fixed128),
    (5, WireType::Fixed32),
    (6, WireType::Fixed256),
    (7, WireType::Extended),
  ] {
    assert_eq!(wire_type as u32, number);
    assert_eq!(WireType::of((9 << 3) | number), wire_type);
  }
}

#[test]
#[should_panic(expected = "a tag is a number from 1 to 536870911")]
fn a_tag_of_zero() {
  identifier(0, WireType::Varint);
}

#[test]
#[should_panic(expected = "a tag is a number from 1 to 536870911")]
fn a_tag_out_of_range() {
  identifier(MAX_TAG + 1, WireType::Varint);
}
