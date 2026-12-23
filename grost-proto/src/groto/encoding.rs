//! The encodings of a scalar, for [`ScalarMarker`](crate::marker::ScalarMarker).

/// A varint. A signed number is zigzag-coded first.
pub struct Varint;

/// One byte. It lives only inside a packed list.
pub struct Fixed8;

/// 2 bytes. It lives only inside a packed list.
pub struct Fixed16;

/// 4 bytes.
pub struct Fixed32;

/// 8 bytes.
pub struct Fixed64;

/// 16 bytes.
pub struct Fixed128;

/// 32 bytes.
pub struct Fixed256;
