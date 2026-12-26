//! A container that comes as one record for each element, under the field's own tag. Records of other
//! fields may stand between them.
//!
//! The writer of a field picks this or one packed record, and a reader takes both. An empty container
//! is always one packed record, for otherwise nothing would say that it is there. To write a container
//! packed, call [`put`](super::field::put) with [`StreamIds::packed`].
//!
//! The derive calls it, and the two are released in one step. So it can change in any release.

use core::convert::Infallible;

use vitrina::Presence;

use super::{
  Groto, Out, WireType,
  field::{Head, stream_wire},
};
use crate::{
  codec::{EachEntry, EachRef, Encode, ItemWriter, PartialEncode, Select, Whole},
  context::{SizeCx, WriteCx},
  error::EncodeError,
  marker::Wire,
  selector::Want,
};

/// The identifiers of a container field: of the whole field, of one element, of a null one.
///
/// Make it in a constant. A tag that is out of range is a compile error then.
#[derive(Debug, Clone, Copy)]
pub struct StreamIds {
  packed: Head,
  element: Head,
  null: Head,
  /// Whether a varint element is zigzag-coded.
  zigzag: bool,
  /// Whether an element may be null.
  nullable: bool,
}

impl StreamIds {
  /// Of a list or a set. `M` is the marker of an element behind an identifier of its own.
  ///
  /// An element that is itself a container is written as `LengthDelimited`, so that `Packed` under
  /// this tag is always the whole field.
  ///
  /// # Panics
  ///
  /// As [`Head::field`] does.
  pub const fn list<M: Wire<Groto>>(tag: u32) -> Self {
    match stream_wire(M::WIRE_TYPE) {
      Some(wire_type) => Self::of(tag, wire_type, M::ZIGZAG, M::NULLABLE),
      None => panic!("an encoding that lives only inside a packed list has no wire type"),
    }
  }

  /// Of a map. Each entry is `LengthDelimited`, and none is null.
  ///
  /// # Panics
  ///
  /// For a tag that is out of range.
  pub const fn map(tag: u32) -> Self {
    Self::of(tag, WireType::LengthDelimited, false, false)
  }

  const fn of(tag: u32, element: WireType, zigzag: bool, nullable: bool) -> Self {
    Self {
      packed: Head::record(tag, WireType::Packed),
      element: Head::record(tag, element),
      null: Head::null_element(tag),
      zigzag,
      nullable,
    }
  }

  #[inline]
  pub(super) const fn zigzag(&self) -> bool {
    self.zigzag
  }

  #[inline]
  pub(super) const fn nullable(&self) -> bool {
    self.nullable
  }

  /// Of the whole field in one packed record.
  #[inline]
  pub const fn packed(&self) -> &Head {
    &self.packed
  }

  /// Of one element, or of one entry of a map.
  #[inline]
  pub const fn element(&self) -> &Head {
    &self.element
  }

  /// Of an element that is null. It is the whole record.
  #[inline]
  pub const fn null(&self) -> &Head {
    &self.null
  }
}

/// A container without elements: its length, and the count 0.
const EMPTY: [u8; 2] = [1, 0];

/// How many bytes the empty container takes that is written in place of a stream without elements.
#[inline]
fn empty_len(ids: &StreamIds) -> usize {
  ids.packed.as_bytes().len() + EMPTY.len()
}

fn write_empty(ids: &StreamIds, out: &mut Out<'_>) -> Result<(), EncodeError> {
  out.put(ids.packed.as_bytes())?;
  out.put(&EMPTY)
}

/// How many bytes [`write_list`] writes.
pub fn list_len<M, E, L, W>(ids: &StreamIds, list: &L, how: &W, cx: &mut SizeCx<'_, Groto>) -> usize
where
  M: Wire<Groto>,
  E: ?Sized,
  L: EachRef<E> + ?Sized,
  W: ItemWriter<Groto, M, E>,
{
  let (mut empty, mut bytes) = (true, 0_usize);
  let Ok(()) = list.each(|item: &E| -> Result<(), Infallible> {
    empty = false;
    let record = if how.present(item) {
      let head = ids.element.as_bytes().len();
      head.saturating_add(how.len(item, cx))
    } else {
      ids.null.as_bytes().len()
    };
    bytes = bytes.saturating_add(record);
    Ok(())
  });
  if empty { empty_len(ids) } else { bytes }
}

/// Writes a list or a set as one record for each element. `M` is the marker of an element behind an
/// identifier of its own, the one that `ids` was made with, and `how` writes each element.
///
/// # Errors
///
/// Those of the writer and of `how`.
pub fn write_list<M, E, L, W>(
  ids: &StreamIds,
  list: &L,
  how: &W,
  out: &mut Out<'_>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  M: Wire<Groto>,
  E: ?Sized,
  L: EachRef<E> + ?Sized,
  W: ItemWriter<Groto, M, E>,
{
  let mut empty = true;
  list.each(|item: &E| -> Result<(), EncodeError> {
    empty = false;
    if how.present(item) {
      out.put(ids.element.as_bytes())?;
      how.write(item, out, cx)
    } else {
      out.put(ids.null.as_bytes())
    }
  })?;
  if empty { write_empty(ids, out) } else { Ok(()) }
}

/// How many bytes [`write_map`] writes.
pub fn map_len<KM, VM, K, V, C, W>(
  ids: &StreamIds,
  map: &C,
  how: &W,
  cx: &mut SizeCx<'_, Groto>,
) -> usize
where
  KM: Wire<Groto>,
  VM: Wire<Groto>,
  K: Encode<Groto, KM>,
  C: EachEntry<K, V> + ?Sized,
  W: ItemWriter<Groto, VM, V>,
{
  let (mut empty, mut bytes) = (true, 0_usize);
  let Ok(()) = map.each(|key: &K, value: &V| -> Result<(), Infallible> {
    empty = false;
    let entry = cx.delimited(|cx| {
      let head = const { Head::field::<KM>(1) };
      let mut part = <K as Encode<Groto, KM>>::encoded_len(key, cx);
      part = part.saturating_add(head.as_bytes().len());
      if how.present(value) {
        let head = const { Head::field::<VM>(2) };
        part = part
          .saturating_add(head.as_bytes().len())
          .saturating_add(how.len(value, cx));
      }
      part
    });
    bytes = bytes
      .saturating_add(ids.element.as_bytes().len())
      .saturating_add(entry);
    Ok(())
  });
  if empty { empty_len(ids) } else { bytes }
}

/// Writes a map as one record for each entry. `KM` and `VM` are the markers of a key and of a value
/// behind an identifier of its own. A key is written whole, and `how` writes each value. For a null
/// the value is left out.
///
/// # Errors
///
/// Those of the writer, of the keys and of `how`, and
/// [`SizeMismatch`](EncodeError::SizeMismatch) when an entry is another one than it was in the first
/// pass.
pub fn write_map<KM, VM, K, V, C, W>(
  ids: &StreamIds,
  map: &C,
  how: &W,
  out: &mut Out<'_>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  KM: Wire<Groto>,
  VM: Wire<Groto>,
  K: Encode<Groto, KM>,
  C: EachEntry<K, V> + ?Sized,
  W: ItemWriter<Groto, VM, V>,
{
  let mut empty = true;
  map.each(|key: &K, value: &V| -> Result<(), EncodeError> {
    empty = false;
    out.put(ids.element.as_bytes())?;
    cx.delimited(out, |out, cx| {
      out.put(const { Head::field::<KM>(1) }.as_bytes())?;
      <K as Encode<Groto, KM>>::encode(key, out, cx)?;
      if how.present(value) {
        out.put(const { Head::field::<VM>(2) }.as_bytes())?;
        how.write(value, out, cx)?;
      }
      Ok(())
    })
  })?;
  if empty { write_empty(ids, out) } else { Ok(()) }
}

/// How many bytes [`write_list_through`] writes.
pub(super) fn list_len_through<M, E, L>(
  ids: &StreamIds,
  list: Option<&L>,
  want: Want<'_, M::Selector>,
  cx: &mut SizeCx<'_, Groto>,
) -> usize
where
  M: Wire<Groto>,
  E: PartialEncode<Groto, M> + ?Sized,
  L: EachRef<E> + ?Sized,
{
  match (list, want) {
    (None, _) | (_, Want::None) => 0,
    (Some(list), Want::All) => list_len::<M, E, L, _>(ids, list, &Whole, cx),
    (Some(list), Want::Part(part)) => list_len::<M, E, L, _>(ids, list, &Select(part), cx),
  }
}

/// Writes what is wanted of each element of a list, as [`write_list`] does and as
/// [`put_through`](super::field::put_through) says. `None` is a list that is not there, and writes
/// nothing.
///
/// # Errors
///
/// As for [`write_list`].
pub(super) fn write_list_through<M, E, L>(
  ids: &StreamIds,
  list: Option<&L>,
  want: Want<'_, M::Selector>,
  out: &mut Out<'_>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  M: Wire<Groto>,
  E: PartialEncode<Groto, M> + ?Sized,
  L: EachRef<E> + ?Sized,
{
  match (list, want) {
    (None, _) | (_, Want::None) => Ok(()),
    (Some(list), Want::All) => write_list::<M, E, L, _>(ids, list, &Whole, out, cx),
    (Some(list), Want::Part(part)) => write_list::<M, E, L, _>(ids, list, &Select(part), out, cx),
  }
}

/// How many bytes [`write_map_through`] writes.
pub(super) fn map_len_through<KM, VM, K, V, C>(
  ids: &StreamIds,
  map: Option<&C>,
  want: Want<'_, VM::Selector>,
  cx: &mut SizeCx<'_, Groto>,
) -> usize
where
  KM: Wire<Groto>,
  VM: Wire<Groto>,
  K: Encode<Groto, KM>,
  V: PartialEncode<Groto, VM>,
  C: EachEntry<K, V> + ?Sized,
{
  match (map, want) {
    (None, _) | (_, Want::None) => 0,
    (Some(map), Want::All) => map_len::<KM, VM, K, V, _, _>(ids, map, &Whole, cx),
    (Some(map), Want::Part(part)) => map_len::<KM, VM, K, V, _, _>(ids, map, &Select(part), cx),
  }
}

/// Writes what is wanted of each value of a map, as [`write_map`] does and as
/// [`put_through`](super::field::put_through) says. A key is written whole. `None` is a map that is not
/// there, and writes nothing.
///
/// # Errors
///
/// As for [`write_map`].
pub(super) fn write_map_through<KM, VM, K, V, C>(
  ids: &StreamIds,
  map: Option<&C>,
  want: Want<'_, VM::Selector>,
  out: &mut Out<'_>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  KM: Wire<Groto>,
  VM: Wire<Groto>,
  K: Encode<Groto, KM>,
  V: PartialEncode<Groto, VM>,
  C: EachEntry<K, V> + ?Sized,
{
  match (map, want) {
    (None, _) | (_, Want::None) => Ok(()),
    (Some(map), Want::All) => write_map::<KM, VM, K, V, _, _>(ids, map, &Whole, out, cx),
    (Some(map), Want::Part(part)) => {
      write_map::<KM, VM, K, V, _, _>(ids, map, &Select(part), out, cx)
    }
  }
}

/// How many bytes [`write_presence_list_through`] writes.
pub(super) fn presence_list_len_through<M, E, L>(
  ids: &StreamIds,
  null: &Head,
  list: Presence<&L>,
  want: Want<'_, M::Selector>,
  cx: &mut SizeCx<'_, Groto>,
) -> usize
where
  M: Wire<Groto>,
  E: PartialEncode<Groto, M> + ?Sized,
  L: EachRef<E> + ?Sized,
{
  match (list, want) {
    (Presence::Absent, _) | (_, Want::None) => 0,
    (Presence::Null, _) => null.as_bytes().len(),
    (Presence::Value(list), want) => list_len_through::<M, E, L>(ids, Some(list), want, cx),
  }
}

/// Writes what is wanted of a three-state streamed list or set.
///
/// # Errors
///
/// As for [`write_list`].
pub(super) fn write_presence_list_through<M, E, L>(
  ids: &StreamIds,
  null: &Head,
  list: Presence<&L>,
  want: Want<'_, M::Selector>,
  out: &mut Out<'_>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  M: Wire<Groto>,
  E: PartialEncode<Groto, M> + ?Sized,
  L: EachRef<E> + ?Sized,
{
  match (list, want) {
    (Presence::Absent, _) | (_, Want::None) => Ok(()),
    (Presence::Null, _) => out.put(null.as_bytes()),
    (Presence::Value(list), want) => write_list_through::<M, E, L>(ids, Some(list), want, out, cx),
  }
}

/// How many bytes [`write_presence_map_through`] writes.
pub(super) fn presence_map_len_through<KM, VM, K, V, C>(
  ids: &StreamIds,
  null: &Head,
  map: Presence<&C>,
  want: Want<'_, VM::Selector>,
  cx: &mut SizeCx<'_, Groto>,
) -> usize
where
  KM: Wire<Groto>,
  VM: Wire<Groto>,
  K: Encode<Groto, KM>,
  V: PartialEncode<Groto, VM>,
  C: EachEntry<K, V> + ?Sized,
{
  match (map, want) {
    (Presence::Absent, _) | (_, Want::None) => 0,
    (Presence::Null, _) => null.as_bytes().len(),
    (Presence::Value(map), want) => map_len_through::<KM, VM, K, V, C>(ids, Some(map), want, cx),
  }
}

/// Writes what is wanted of a three-state streamed map.
///
/// # Errors
///
/// As for [`write_map`].
pub(super) fn write_presence_map_through<KM, VM, K, V, C>(
  ids: &StreamIds,
  null: &Head,
  map: Presence<&C>,
  want: Want<'_, VM::Selector>,
  out: &mut Out<'_>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  KM: Wire<Groto>,
  VM: Wire<Groto>,
  K: Encode<Groto, KM>,
  V: PartialEncode<Groto, VM>,
  C: EachEntry<K, V> + ?Sized,
{
  match (map, want) {
    (Presence::Absent, _) | (_, Want::None) => Ok(()),
    (Presence::Null, _) => out.put(null.as_bytes()),
    (Presence::Value(map), want) => {
      write_map_through::<KM, VM, K, V, C>(ids, Some(map), want, out, cx)
    }
  }
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
