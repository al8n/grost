use std::{vec, vec::Vec};

use super::*;
use crate::{
  error::DecodeErrorKind::{LengthMismatch, OverlongVarint},
  groto::encoding::{Fixed32, Varint},
  marker::{NullMarker, ScalarMarker},
  testing::{read, read_within, written, written_part},
};

type Fixed = ScalarMarker<u32, Fixed32>;
type Varints = ScalarMarker<u32, Varint>;

/// `[1, 300]` under each encoding.
const FIXED: &[u8] = &[0x09, 0x02, 1, 0, 0, 0, 0x2c, 0x01, 0, 0];
const VARINTS: &[u8] = &[0x04, 0x02, 0x01, 0xac, 0x02];

/// A view that was read under one encoding is written in the one that it is written under.
#[test]
fn each_encoding_from_each() {
  let views = [
    read::<ListMarker<Fixed>, Numbers<'_, u32>>(FIXED).unwrap(),
    read::<ListMarker<Varints>, Numbers<'_, u32>>(VARINTS).unwrap(),
    Numbers::from_slice(&[1, 300]),
  ];
  assert_eq!(
    views.each_ref().map(Numbers::is_indexed),
    [true, false, true]
  );
  for view in &views {
    assert_eq!(view.to_vec(), [1, 300]);
    assert_eq!(written::<ListMarker<Fixed>, _>(view), FIXED);
    assert_eq!(written::<ListMarker<Varints>, _>(view), VARINTS);
    assert_eq!(written_part::<ListMarker<Fixed>, _>(view), FIXED);
    assert_eq!(written_part::<ListMarker<Varints>, _>(view), VARINTS);
  }
  let list = vec![1_u32, 300];
  assert_eq!(written::<ListMarker<Varints>, _>(&list), VARINTS);
  assert_eq!(
    read::<ListMarker<Varints>, Vec<u32>>(VARINTS),
    Ok(vec![1, 300])
  );
}

#[test]
fn each_encoding_from_each_with_a_null() {
  const FIXED: &[u8] = &[0x0e, 0x07, 0b101, 1, 0, 0, 0, 0, 0, 0, 0, 0x2c, 0x01, 0, 0];
  const VARINTS: &[u8] = &[0x06, 0x07, 0b101, 0x01, 0x00, 0xac, 0x02];
  let list = [Some(1), None, Some(300)];
  let views = [
    read::<ListMarker<NullMarker<Fixed>>, Numbers<'_, Option<u32>>>(FIXED).unwrap(),
    read::<ListMarker<NullMarker<Varints>>, Numbers<'_, Option<u32>>>(VARINTS).unwrap(),
    Numbers::from_slice(&list),
  ];
  for view in &views {
    assert_eq!(view.to_vec(), list);
    assert_eq!(written::<ListMarker<NullMarker<Fixed>>, _>(view), FIXED);
    assert_eq!(written::<ListMarker<NullMarker<Varints>>, _>(view), VARINTS);
  }
}

#[test]
fn varints_that_are_refused() {
  for (bytes, refusal) in [
    (&[0x03, 0x01, 0x80, 0x00][..], (OverlongVarint, 2)),
    (&[0x02, 0x02, 0x01], (LengthMismatch, 1)),
    (&[0x03, 0x01, 0x01, 0x01], (LengthMismatch, 3)),
  ] {
    let view = read::<ListMarker<Varints>, Numbers<'_, u32>>(bytes);
    assert_eq!(view.err(), Some(refusal));
    let list = read::<ListMarker<Varints>, Vec<u32>>(bytes);
    assert_eq!(list, Err(refusal));
  }
}

/// A view keeps the bytes of the input, and costs nothing.
#[test]
fn a_view_is_free() {
  let input = FIXED;
  let view = read_within::<ListMarker<Fixed>, Numbers<'_, u32>>(input, 0).unwrap();
  let (_, _, values) = view.as_packed().unwrap();
  assert_eq!(values.as_ptr(), input[2..].as_ptr());
}
