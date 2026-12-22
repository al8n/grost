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
      DecodeErrorKind::DepthLimit,
      "messages are nested more deeply than the limit allows, at byte 7",
    ),
    (
      DecodeErrorKind::MemoryLimit,
      "elements need more memory than the limit allows, at byte 7",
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
