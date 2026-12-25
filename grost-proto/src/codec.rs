//! The codecs: how a value is written and read under a [marker](crate::marker).

use crate::{
  alloc::Global,
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, EncodeError},
  flavor::Flavor,
  limits::Budget,
  marker::Wire,
};

/// Writes a value as `M` under the flavor `F`.
///
/// The two passes have to agree: [`encode`](Self::encode) writes as many bytes as
/// [`encoded_len`](Self::encoded_len) said. A codec that does not is an
/// [`EncodeError::SizeMismatch`] in the container around it, and never more than an error.
pub trait Encode<F: Flavor, M: Wire<F>> {
  /// `false` only for `None` under [`NullMarker`](crate::marker::NullMarker). Whoever writes a value
  /// asks this first.
  #[inline]
  fn present(&self) -> bool {
    true
  }

  /// How many bytes the value takes, its own length included if it has one.
  fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize;

  /// Writes the value.
  ///
  /// # Errors
  ///
  /// Those of the writer.
  fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError>;
}

/// Writes what a selector wants of a value.
///
/// `sel` is not everything, for then the whole encoder is called. It can be nothing: then the value
/// is written, and nothing that stands inside it.
pub trait PartialEncode<F: Flavor, M: Wire<F>>: Encode<F, M> {
  /// How many bytes [`partial_encode`](Self::partial_encode) writes.
  fn partial_encoded_len(&self, sel: &M::Selector, cx: &mut SizeCx<'_, F>) -> usize;

  /// Writes what `sel` wants of the value.
  ///
  /// # Errors
  ///
  /// Those of the writer.
  fn partial_encode(
    &self,
    sel: &M::Selector,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError>;
}

/// Reads a value. One that borrows keeps what the input lends, and then `'de` outlives what is
/// borrowed.
///
/// After an error the reader means nothing any more.
#[diagnostic::on_unimplemented(
  message = "`{Self}` cannot be read as `{M}` under `{F}`",
  note = "a reference is read where the input can lend what it points to: `&str`, and `&[u8]` under the label `bytes`",
  note = "every other reference points to a value that no input holds, so a type with such a field is written and not read",
  note = "a `&'static str` in a type that has a lifetime is not read either: give the field that lifetime",
  note = "here its memory would come from `{A}`. A type is read under the allocator that its own lists and boxes have, so whatever holds it needs the same one. A `String` and a tree of std are read under `Global` alone, and a `packvec::Utf8Bytes<A>` is a text under any"
)]
pub trait Decode<'de, F: Flavor, M: Wire<F>, A = Global>: Sized {
  /// What a null becomes: an element whose slot begins at `at`, or a field that did not come, of the
  /// message that begins there. `None` for every type that has no null.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](DecodeErrorKind::MemoryLimit) at `at`. A null in a `Box` takes memory, though it
  /// costs next to nothing in the input.
  #[inline]
  fn null(at: usize, cx: &mut DecodeCx<'_, F, A>) -> Result<Option<Self>, DecodeError> {
    let _ = (at, cx);
    Ok(None)
  }

  /// Reads one value.
  ///
  /// # Errors
  ///
  /// One for each rule of the encoding that the input breaks, at the item that breaks it, one for
  /// each limit that it exceeds, and [`OutOfMemory`](DecodeErrorKind::OutOfMemory) where the
  /// allocator has none.
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError>;

  /// One more record of the same field, under [`ProtobufMerge`], where records add up. A container adds
  /// the new elements, a message reads the record into itself, and an `Option` and a pointer hand it
  /// inward. Nobody asks for it where the marker says that a later value
  /// [takes the place](crate::marker::Marker::MERGES) of an earlier one, as with a number or a text.
  ///
  /// So there is a default for those alone. A container that leaves this out does not compile where it
  /// is read, for it would lose what came first.
  ///
  /// # Errors
  ///
  /// As for [`decode`](Self::decode). What two containers have in common is refused as
  /// [`DuplicateKey`](DecodeErrorKind::DuplicateKey) or
  /// [`DuplicateElement`](DecodeErrorKind::DuplicateElement) where the value of the record begins, and
  /// so is a [`MemoryLimit`](DecodeErrorKind::MemoryLimit) for the two together.
  ///
  /// [`ProtobufMerge`]: crate::context::DuplicateFieldPolicy::ProtobufMerge
  #[inline]
  fn merge(self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>) -> Result<Self, DecodeError> {
    const { assert!(!M::MERGES, "what adds up needs a `merge` of its own") }
    Self::decode(r, cx)
  }
}

/// Reads what a selector wants of a value.
///
/// After an error the reader means nothing any more.
pub trait PartialDecode<'de, F: Flavor, M: Wire<F>, A = Global>: Sized {
  /// What a null becomes: an element whose slot begins at `at`, or a field that did not come, of the
  /// message that begins there. `None` for every type that has no null.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](DecodeErrorKind::MemoryLimit) at `at`. A null in a `Box` takes memory, though it
  /// costs next to nothing in the input.
  #[inline]
  fn null(at: usize, cx: &mut DecodeCx<'_, F, A>) -> Result<Option<Self>, DecodeError> {
    let _ = (at, cx);
    Ok(None)
  }

  /// Reads one value, and keeps what `sel` wants of it.
  ///
  /// # Errors
  ///
  /// As for [`Decode::decode`].
  fn partial_decode(
    r: &mut F::Reader<'de>,
    sel: &M::Selector,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError>;

  /// One more record of the same field, under [`ProtobufMerge`], where records add up. A container adds
  /// the new elements, a message reads the record into itself, and an `Option` and a pointer hand it
  /// inward. It has a default as [`Decode::merge`] has one, and a name of its own, because many types
  /// are read in both ways.
  ///
  /// # Errors
  ///
  /// As for [`partial_decode`](Self::partial_decode). What two containers have in common is refused as
  /// [`DuplicateKey`](DecodeErrorKind::DuplicateKey) or
  /// [`DuplicateElement`](DecodeErrorKind::DuplicateElement) where the value of the record begins, and
  /// so is a [`MemoryLimit`](DecodeErrorKind::MemoryLimit) for the two together.
  ///
  /// [`ProtobufMerge`]: crate::context::DuplicateFieldPolicy::ProtobufMerge
  #[inline]
  fn partial_merge(
    self,
    r: &mut F::Reader<'de>,
    sel: &M::Selector,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError> {
    const {
      assert!(
        !M::MERGES,
        "what adds up needs a `partial_merge` of its own"
      )
    }
    Self::partial_decode(r, sel, cx)
  }
}

/// How one element of a container is written: [whole](Whole), or [through a selector](Select).
pub trait ItemWriter<F: Flavor, M: Wire<F>, E: ?Sized> {
  /// Whether the element is there, and not a null.
  fn present(&self, item: &E) -> bool;

  /// How many bytes [`write`](Self::write) writes.
  fn len(&self, item: &E, cx: &mut SizeCx<'_, F>) -> usize;

  /// Writes the element, or the slot of a null.
  ///
  /// # Errors
  ///
  /// Those of the element's codec.
  fn write(
    &self,
    item: &E,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError>;
}

/// Writes each element whole.
#[derive(Debug, Clone, Copy)]
pub struct Whole;

/// Writes of each element what the selector wants.
#[derive(Debug, Clone, Copy)]
pub struct Select<'s, S>(pub &'s S);

impl<F: Flavor, M: Wire<F>, E: Encode<F, M> + ?Sized> ItemWriter<F, M, E> for Whole {
  #[inline]
  fn present(&self, item: &E) -> bool {
    item.present()
  }

  #[inline]
  fn len(&self, item: &E, cx: &mut SizeCx<'_, F>) -> usize {
    item.encoded_len(cx)
  }

  #[inline]
  fn write(
    &self,
    item: &E,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    item.encode(out, cx)
  }
}

impl<F: Flavor, M: Wire<F>, E: PartialEncode<F, M> + ?Sized> ItemWriter<F, M, E>
  for Select<'_, M::Selector>
{
  #[inline]
  fn present(&self, item: &E) -> bool {
    item.present()
  }

  #[inline]
  fn len(&self, item: &E, cx: &mut SizeCx<'_, F>) -> usize {
    item.partial_encoded_len(self.0, cx)
  }

  #[inline]
  fn write(
    &self,
    item: &E,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    item.partial_encode(self.0, out, cx)
  }
}

/// Who receives the elements of a container while it is read.
///
/// A sink is told where it stands, because an error names a place in the input, and a sink that gets
/// no reader cannot know one.
///
/// A flavor that says a count gives as many elements. A sink that makes room for them checks that
/// there is some left before it takes one more: a `Vec` that is full would make room by itself, and
/// end the process where there is none.
pub trait Elements<'de, F: Flavor, A = Global> {
  /// Once, before element 0. `at` is where the count stands. `None`: this flavor does not know the
  /// count ahead.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](DecodeErrorKind::MemoryLimit) when the elements need more memory
  /// than is left.
  fn begin(
    &mut self,
    count: Option<usize>,
    at: usize,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<(), DecodeError>;

  /// Reads one element that is there. Where [`begin`](Self::begin) was told no count, this charges it
  /// once it is read, and before it is kept.
  ///
  /// # Errors
  ///
  /// Those of the element's codec, and [`MemoryLimit`](DecodeErrorKind::MemoryLimit) when the element
  /// needs more memory than is left.
  fn value(
    &mut self,
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<(), DecodeError>;

  /// A null. Its slot begins at `at`. Where [`begin`](Self::begin) was told no count, this charges
  /// the element, as [`value`](Self::value) does.
  ///
  /// # Errors
  ///
  /// [`UnexpectedNullElement`](DecodeErrorKind::UnexpectedNullElement) when the elements have no null,
  /// and [`MemoryLimit`](DecodeErrorKind::MemoryLimit) when the element needs more memory than is
  /// left.
  fn null(&mut self, at: usize, cx: &mut DecodeCx<'_, F, A>) -> Result<(), DecodeError>;
}

/// Who receives the entries of a map while it is read.
///
/// An entry arrives as [`key`](Self::key), and then as [`value`](Self::value) or
/// [`null`](Self::null), because the keys and the values of a map can stand in two columns.
pub trait Entries<'de, F: Flavor, A = Global> {
  /// Once, before the first entry. `at` is where the count stands. `None`: this flavor does not know
  /// the count ahead.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](DecodeErrorKind::MemoryLimit) when the entries need more memory than is left.
  fn begin(
    &mut self,
    count: Option<usize>,
    at: usize,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<(), DecodeError>;

  /// Reads the key of the next entry. Where [`begin`](Self::begin) was told no count, this charges the
  /// entry once its key is read, and before it is kept.
  ///
  /// # Errors
  ///
  /// Those of the key's codec, [`DuplicateKey`](DecodeErrorKind::DuplicateKey) at a key that was
  /// there before, and [`MemoryLimit`](DecodeErrorKind::MemoryLimit) when the entry needs more memory
  /// than is left.
  fn key(&mut self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F, A>)
  -> Result<(), DecodeError>;

  /// Reads the value of that key, one that is there.
  ///
  /// # Errors
  ///
  /// Those of the value's codec.
  fn value(
    &mut self,
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<(), DecodeError>;

  /// The value of that key is a null. Its slot begins at `at`.
  ///
  /// # Errors
  ///
  /// [`UnexpectedNullElement`](DecodeErrorKind::UnexpectedNullElement) when the values have no null,
  /// and [`MemoryLimit`](DecodeErrorKind::MemoryLimit) when the null needs more memory than is left.
  fn null(&mut self, at: usize, cx: &mut DecodeCx<'_, F, A>) -> Result<(), DecodeError>;
}

/// A container that is filled one element at a time, because each came in a record of its own.
///
/// `E` is what an element becomes: `T`, `Option<T>` or `(K, V)`. A container of another crate can have
/// it too.
///
/// What the container takes for an element is charged before it is taken, and it is taken in a way
/// that can be refused. [`Budget::make_room`](crate::limits::Budget#method.make_room) does both for
/// a `Vec`.
pub trait Grow<'a, F: Flavor, E, A = Global>: Sized {
  /// Adds one element, and makes the container for the first one.
  ///
  /// `at` is where the element's record begins, and `record` is that record. A container that keeps where
  /// its records stand asks it for the message from the first of them on, and refuses the record where
  /// that is none of this message's. What the element takes in the container is charged before it is
  /// added.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](DecodeErrorKind::MemoryLimit) when the element needs more memory than is left,
  /// and [`DuplicateKey`](DecodeErrorKind::DuplicateKey) or
  /// [`DuplicateElement`](DecodeErrorKind::DuplicateElement) for one that was there before. Each is at
  /// `at`.
  fn grow(
    container: &mut Option<Self>,
    item: E,
    at: usize,
    record: F::Record<'a>,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<(), DecodeError>;

  /// Adds all of `more`, a second container under the same field, where a policy allows it. `at` and
  /// `record` are as for [`grow`](Self::grow).
  ///
  /// Whoever read `more` has charged for what `more` holds in memory. So this charges only for what
  /// neither of the two has paid for.
  ///
  /// # Errors
  ///
  /// As for [`grow`](Self::grow).
  fn join(
    self,
    more: Self,
    at: usize,
    record: F::Record<'a>,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError>;
}

/// Shows each element by reference, as often as it is asked. A container is written from it where
/// each element has a record of its own.
///
/// It is no iterator, because a view of numbers makes each number on the way and holds none.
pub trait EachRef<E: ?Sized> {
  /// Gives each element to `f`, in order, until one is refused.
  ///
  /// # Errors
  ///
  /// The first one of `f`.
  fn each<X>(&self, f: impl FnMut(&E) -> Result<(), X>) -> Result<(), X>;
}

/// Shows each entry of a map by reference, as often as it is asked. A map is written from it where each
/// entry has a record of its own.
///
/// It is no iterator, for the reason that [`EachRef`] is none.
pub trait EachEntry<K, V> {
  /// Gives each entry to `f`, in the order of the map, until one is refused.
  ///
  /// # Errors
  ///
  /// The first one of `f`.
  fn each<X>(&self, f: impl FnMut(&K, &V) -> Result<(), X>) -> Result<(), X>;
}

/// How a borrowed list is read: `Vec<R>` collects, and a view of numbers keeps the bytes.
pub trait ReadList<'a, F: Flavor, M: Wire<F>, R, A = Global>: Sized {
  /// The whole list, as one value. `one` reads an element, and `null` makes a null one.
  ///
  /// # Errors
  ///
  /// Those of [`Flavor::read_list`].
  fn read(
    r: &mut F::Reader<'a>,
    null: impl Fn(usize, &mut DecodeCx<'_, F, A>) -> Result<Option<R>, DecodeError>,
    one: impl FnMut(&mut F::Reader<'a>, &mut DecodeCx<'_, F, A>) -> Result<R, DecodeError>,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self, DecodeError>;
}

/// The sink that makes elements: `null` and `one` say how, and `put` where they go.
pub(crate) struct Each<N, D, P> {
  null: N,
  one: D,
  put: P,
  counted: bool,
}

impl<N, D, P> Each<N, D, P> {
  #[inline]
  pub(crate) const fn new(null: N, one: D, put: P) -> Self {
    Self {
      null,
      one,
      put,
      counted: false,
    }
  }
}

/// Where an [`Each`] puts its elements.
pub(crate) trait Put<R> {
  /// Makes room for exactly `n` elements, and takes what that costs from the `budget` first.
  fn reserve<A>(&mut self, n: usize, at: usize, budget: &mut Budget<A>) -> Result<(), DecodeError>;

  /// The same for `item` alone, when nobody said how many will come.
  fn room_for<A>(&mut self, item: &R, at: usize, budget: &mut Budget<A>)
  -> Result<(), DecodeError>;

  /// Takes an element for which there is room. `at` is where it began.
  fn put(&mut self, item: R, at: usize) -> Result<(), DecodeError>;
}

impl<'de, F, A, R, N, D, P> Elements<'de, F, A> for Each<N, D, P>
where
  F: Flavor,
  N: Fn(usize, &mut DecodeCx<'_, F, A>) -> Result<Option<R>, DecodeError>,
  D: FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F, A>) -> Result<R, DecodeError>,
  P: Put<R>,
{
  #[inline]
  fn begin(
    &mut self,
    count: Option<usize>,
    at: usize,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<(), DecodeError> {
    self.counted = count.is_some();
    if let Some(count) = count {
      self.put.reserve(count, at, cx.budget())?;
    }
    Ok(())
  }

  #[inline]
  fn value(
    &mut self,
    r: &mut F::Reader<'de>,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<(), DecodeError> {
    let at = F::offset(r);
    let item = (self.one)(r, cx)?;
    if !self.counted {
      self.put.room_for(&item, at, cx.budget())?;
    }
    self.put.put(item, at)
  }

  #[inline]
  fn null(&mut self, at: usize, cx: &mut DecodeCx<'_, F, A>) -> Result<(), DecodeError> {
    let item =
      (self.null)(at, cx)?.ok_or(DecodeError::new(DecodeErrorKind::UnexpectedNullElement, at))?;
    if !self.counted {
      self.put.room_for(&item, at, cx.budget())?;
    }
    self.put.put(item, at)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) use pairs::{Pairs, PutEntry};

#[cfg(any(feature = "std", feature = "alloc"))]
mod pairs {
  use super::*;

  /// The sink that makes entries: `one_key`, `null` and `one` say how, and `put` where they go.
  pub(crate) struct Pairs<K, KD, N, D, P> {
    one_key: KD,
    null: N,
    one: D,
    put: P,
    /// The key whose value did not come yet.
    key: Option<K>,
    counted: bool,
  }

  impl<K, KD, N, D, P> Pairs<K, KD, N, D, P> {
    #[inline]
    pub(crate) const fn new(one_key: KD, null: N, one: D, put: P) -> Self {
      Self {
        one_key,
        null,
        one,
        put,
        key: None,
        counted: false,
      }
    }
  }

  /// Where a [`Pairs`] puts its entries.
  pub(crate) trait PutEntry<K, V> {
    /// Makes room for exactly `n` entries, and takes what that costs from the `budget` first.
    fn reserve<A>(
      &mut self,
      n: usize,
      at: usize,
      budget: &mut Budget<A>,
    ) -> Result<(), DecodeError>;

    /// The same for the entry of `key` alone, when nobody said how many will come.
    fn room_for<A>(
      &mut self,
      key: &K,
      at: usize,
      budget: &mut Budget<A>,
    ) -> Result<(), DecodeError>;

    /// Whether this key is there already, and may not come again.
    fn refuses(&self, key: &K) -> bool;

    /// Takes an entry for which there is room. `at` is where its value stands.
    fn put(&mut self, key: K, value: V, at: usize) -> Result<(), DecodeError>;
  }

  impl<K, KD, N, D, P> Pairs<K, KD, N, D, P> {
    /// The key of the entry whose value stands at `at`. A flavor that gives a value without a key
    /// breaks the contract of [`Entries`].
    #[inline]
    fn take_key(&mut self, at: usize) -> Result<K, DecodeError> {
      self
        .key
        .take()
        .ok_or(DecodeError::new(DecodeErrorKind::InvalidEntry, at))
    }
  }

  impl<'de, F, A, K, V, KD, N, D, P> Entries<'de, F, A> for Pairs<K, KD, N, D, P>
  where
    F: Flavor,
    KD: FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F, A>) -> Result<K, DecodeError>,
    N: Fn(usize, &mut DecodeCx<'_, F, A>) -> Result<Option<V>, DecodeError>,
    D: FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F, A>) -> Result<V, DecodeError>,
    P: PutEntry<K, V>,
  {
    #[inline]
    fn begin(
      &mut self,
      count: Option<usize>,
      at: usize,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<(), DecodeError> {
      self.counted = count.is_some();
      if let Some(count) = count {
        self.put.reserve(count, at, cx.budget())?;
      }
      Ok(())
    }

    // A repeat is refused here and not when the entry is put, so that the key is named before a fault
    // in its value.
    #[inline]
    fn key(
      &mut self,
      r: &mut F::Reader<'de>,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<(), DecodeError> {
      let at = F::offset(r);
      let key = (self.one_key)(r, cx)?;
      if self.put.refuses(&key) {
        return Err(DecodeError::new(DecodeErrorKind::DuplicateKey, at));
      }
      // Behind the question above, so that a repeat is never a matter of memory.
      if !self.counted {
        self.put.room_for(&key, at, cx.budget())?;
      }
      self.key = Some(key);
      Ok(())
    }

    #[inline]
    fn value(
      &mut self,
      r: &mut F::Reader<'de>,
      cx: &mut DecodeCx<'_, F, A>,
    ) -> Result<(), DecodeError> {
      let at = F::offset(r);
      let key = self.take_key(at)?;
      let value = (self.one)(r, cx)?;
      self.put.put(key, value, at)
    }

    #[inline]
    fn null(&mut self, at: usize, cx: &mut DecodeCx<'_, F, A>) -> Result<(), DecodeError> {
      let key = self.take_key(at)?;
      let value =
        (self.null)(at, cx)?.ok_or(DecodeError::new(DecodeErrorKind::UnexpectedNullElement, at))?;
      self.put.put(key, value, at)
    }
  }
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
