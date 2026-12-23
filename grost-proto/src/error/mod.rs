//! Why a value could not be written, and why an input was refused.

mod decode;
mod encode;

pub use decode::{DecodeError, DecodeErrorKind};
pub use encode::{EncodeError, NoRoom};
