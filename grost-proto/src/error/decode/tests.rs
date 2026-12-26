#[cfg(not(feature = "std"))]
extern crate std;

use std::string::ToString;

use super::*;

#[test]
fn error_text() {
  for (kind, text) in [
    (
      DecodeErrorKind::UnexpectedEnd,
      "a value runs past the end, at byte 7",
    ),
    (
      DecodeErrorKind::OverlongVarint,
      "a varint has more bytes than its number needs, at byte 7",
    ),
    (
      DecodeErrorKind::IntegerOverflow,
      "a varint does not fit its width, at byte 7",
    ),
    (
      DecodeErrorKind::InvalidTag,
      "a field has the tag 0, at byte 7",
    ),
    (
      DecodeErrorKind::InvalidExtension,
      "an extended record has the code 0, or is a null with a length, at byte 7",
    ),
    (
      DecodeErrorKind::LengthMismatch,
      "a count does not fit the bytes that it counts, at byte 7",
    ),
    (
      DecodeErrorKind::NullsInEmptyContainer,
      "an empty container says that it holds nulls, at byte 7",
    ),
    (
      DecodeErrorKind::NoNullInBitmap,
      "a bitmap without a null in it, at byte 7",
    ),
    (
      DecodeErrorKind::NonZeroBitmapPadding,
      "a bitmap has a bit behind the last element, at byte 7",
    ),
    (
      DecodeErrorKind::NonZeroNullSlot,
      "the slot of a null is not zero, at byte 7",
    ),
    (
      DecodeErrorKind::UnexpectedNull,
      "a null record where the field may not be null, at byte 7",
    ),
    (
      DecodeErrorKind::UnexpectedNullElement,
      "a null element where none may be, at byte 7",
    ),
    (
      DecodeErrorKind::UnexpectedElement,
      "an element by itself, where a container has to come in one piece, at byte 7",
    ),
    (
      DecodeErrorKind::DuplicateField,
      "a field comes twice, at byte 7",
    ),
    (
      DecodeErrorKind::MixedDelivery,
      "a container comes as a whole and by single elements, at byte 7",
    ),
    (
      DecodeErrorKind::MissingField("Sample.sizes"),
      "the field `Sample.sizes` is missing, and it may not be null, at byte 7",
    ),
    (
      DecodeErrorKind::DuplicateKey,
      "a map has a key twice, at byte 7",
    ),
    (
      DecodeErrorKind::DuplicateElement,
      "a set has an element twice, at byte 7",
    ),
    (
      DecodeErrorKind::InvalidEntry,
      "an entry of a map is not a key and then a value, at byte 7",
    ),
    (
      DecodeErrorKind::InvalidBool,
      "a bool is neither 0 nor 1, at byte 7",
    ),
    (
      DecodeErrorKind::InvalidChar,
      "a number that is no char, at byte 7",
    ),
    (
      DecodeErrorKind::InvalidUtf8,
      "a text is not utf-8, at byte 7",
    ),
    (
      DecodeErrorKind::UnknownEnumValue,
      "a number that the enum does not list, at byte 7",
    ),
    (
      DecodeErrorKind::Rejected(Rejected::new("zero")),
      "the type of the field refuses the value: zero, at byte 7",
    ),
    (
      DecodeErrorKind::InvalidSelector,
      "a selector breaks a rule of its form, at byte 7",
    ),
    (
      DecodeErrorKind::DepthLimit,
      "messages are nested more deeply than the limit allows, at byte 7",
    ),
    (
      DecodeErrorKind::MemoryLimit,
      "elements need more memory than the limit allows, at byte 7",
    ),
    (
      DecodeErrorKind::OutOfMemory,
      "the allocator gave no memory, at byte 7",
    ),
    (
      DecodeErrorKind::UnknownFieldLimit,
      "there are more unknown fields than the limit allows, at byte 7",
    ),
  ] {
    let error = DecodeError::new(kind, 7);
    assert_eq!((error.kind(), error.offset()), (kind, 7));
    assert_eq!(error.to_string(), text);
  }
}
