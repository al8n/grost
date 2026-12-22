//! groto, the binary format.

mod key;
mod reader;

pub use key::{Key, MAX_TAG, NULL, NULL_ELEMENT, WireType, identifier};
pub use reader::Reader;
