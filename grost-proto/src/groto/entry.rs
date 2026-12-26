use super::{Groto, Reader, field::Head};
use crate::{
  context::DecodeCx,
  error::{DecodeError, DecodeErrorKind},
  marker::Wire,
};

/// Reads one entry of a map that comes as a stream, from its length on: a key, then a value, and
/// nothing else.
///
/// `KM` and `VM` are the markers of a key and of a value behind an identifier of its own. `key` and
/// `value` read them, and where the entry has no value, `null` answers as
/// [`Decode::null`](crate::codec::Decode::null) does.
///
/// # Errors
///
/// Those of `key`, `value` and `null`, those of [`Reader::key`] for the identifiers, and
/// [`InvalidEntry`](DecodeErrorKind::InvalidEntry):
/// - at an identifier that is not the one of the part which has to stand there;
/// - at the end of an entry that lacks its key, or its value when a value may not be null;
/// - at a byte behind the value.
pub fn read_entry<'de, KM, VM, K, V, A>(
  r: &mut Reader<'de>,
  cx: &mut DecodeCx<'_, Groto, A>,
  key: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto, A>) -> Result<K, DecodeError>,
  value: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto, A>) -> Result<V, DecodeError>,
  null: impl FnOnce(usize, &mut DecodeCx<'_, Groto, A>) -> Result<Option<V>, DecodeError>,
) -> Result<(K, V), DecodeError>
where
  KM: Wire<Groto>,
  VM: Wire<Groto>,
{
  let mut entry = r.delimited()?;
  let invalid = |at| DecodeError::new(DecodeErrorKind::InvalidEntry, at);

  let at = entry.offset();
  if !next_is(&mut entry, const { Head::field::<KM>(1) }.identifier())? {
    return Err(invalid(at));
  }
  let key = key(&mut entry, cx)?;

  let at = entry.offset();
  if entry.is_empty() {
    let value = null(at, cx)?.ok_or(invalid(at))?;
    return Ok((key, value));
  }
  if !next_is(&mut entry, const { Head::field::<VM>(2) }.identifier())? {
    return Err(invalid(at));
  }
  let value = value(&mut entry, cx)?;
  if !entry.is_empty() {
    return Err(invalid(entry.offset()));
  }
  Ok((key, value))
}

/// Whether the next record has this identifier. At the end there is none.
#[inline]
fn next_is(entry: &mut Reader<'_>, identifier: u32) -> Result<bool, DecodeError> {
  let key = entry.key()?;
  Ok(key.is_some_and(|key| key.identifier() == identifier))
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
