//! What the unit tests share: a value to bytes and back, in each way that there is.

use core::{
  alloc::Layout,
  cell::{Cell, RefCell},
  fmt::Debug,
  ptr::NonNull,
};
use std::{vec, vec::Vec};

use crate::{
  alloc::{AllocError, Allocator, Global},
  codec::{Decode, Encode, PartialDecode, PartialEncode},
  context::{Common, DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, EncodeError},
  groto::{Context, Groto, Out, Reader},
  limits::{Budget, Limits},
  marker::{Marker, Wire},
  selector::Selector,
  shape::{Encodable, IntoOwnedShape, OwnedShape, Selectable, Shape},
};

pub(crate) type Refusal = (DecodeErrorKind, usize);
/// The marker of `T` behind an identifier.
pub(crate) type Single<T> = <T as Encodable<Groto>>::Single;

/// Runs both passes, and then the second one alone. They have to write the same.
pub(crate) fn both_ways(
  size: impl Fn(&mut SizeCx<'_, Groto>) -> usize,
  write: impl Fn(&mut Out<'_>, &mut WriteCx<'_, Groto>) -> Result<(), EncodeError>,
) -> Vec<u8> {
  let context = Context::default();
  let mut sizes = SizeCx::new(&context);
  let len = size(&mut sizes);

  let mut memory = vec![0xff; len];
  let mut cx = WriteCx::after(sizes).unwrap();
  let mut out = Out::new(&mut memory);
  write(&mut out, &mut cx).unwrap();
  cx.finish().unwrap();
  assert_eq!(out.finish().len(), len);

  let mut again = vec![0xff; len];
  let mut cx = WriteCx::new(&context);
  let mut out = Out::new(&mut again);
  write(&mut out, &mut cx).unwrap();
  cx.finish().unwrap();
  assert_eq!(out.finish().len(), len);

  assert_eq!(memory, again);
  memory
}

/// The bytes of a whole value under `M`.
pub(crate) fn written<M, T>(value: &T) -> Vec<u8>
where
  M: Wire<Groto>,
  T: Encode<Groto, M> + ?Sized,
{
  both_ways(|cx| value.encoded_len(cx), |out, cx| value.encode(out, cx))
}

/// The bytes of a value through the partial encoder, with everything selected.
pub(crate) fn written_part<M, T>(value: &T) -> Vec<u8>
where
  M: Wire<Groto>,
  T: PartialEncode<Groto, M> + ?Sized,
{
  let all = <M as Marker>::Selector::ALL;
  both_ways(
    |cx| value.partial_encoded_len(&all, cx),
    |out, cx| value.partial_encode(&all, out, cx),
  )
}

fn read_with<'de, T>(
  bytes: &'de [u8],
  memory: usize,
  f: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto>) -> Result<T, DecodeError>,
) -> Result<T, Refusal> {
  let limits = Limits::DEFAULT.with_element_memory(memory);
  let context = Context::default().with_common(Common::default().with_limits(limits));
  let mut r = Reader::new(bytes);
  let value =
    f(&mut r, &mut DecodeCx::new(&context)).map_err(|error| (error.kind(), error.offset()))?;
  assert!(r.is_empty());
  Ok(value)
}

/// Reads all of `bytes` as `M`, with so much memory for the elements.
pub(crate) fn read_within<'de, M, T>(bytes: &'de [u8], memory: usize) -> Result<T, Refusal>
where
  M: Wire<Groto>,
  T: Decode<'de, Groto, M>,
{
  read_with(bytes, memory, T::decode)
}

/// Reads all of `bytes` as `M`.
pub(crate) fn read<'de, M, T>(bytes: &'de [u8]) -> Result<T, Refusal>
where
  M: Wire<Groto>,
  T: Decode<'de, Groto, M>,
{
  read_within::<M, T>(bytes, 1 << 20)
}

fn read_part<'de, M, T>(bytes: &'de [u8], memory: usize) -> Result<T, Refusal>
where
  M: Wire<Groto>,
  T: PartialDecode<'de, Groto, M>,
{
  let all = <M as Marker>::Selector::ALL;
  read_with(bytes, memory, |r, cx| T::partial_decode(r, &all, cx))
}

/// Reads all of `bytes` as a borrowed `T`.
pub(crate) fn borrow<'a, T: Shape<Groto> + 'a>(
  bytes: &'a [u8],
  memory: usize,
) -> Result<T::Ref<'a>, Refusal> {
  read_with(bytes, memory, T::decode_ref)
}

/// The same through the partial decoder, with everything selected.
fn borrow_part<'a, T: Shape<Groto> + 'a>(
  bytes: &'a [u8],
  memory: usize,
) -> Result<T::PartialRef<'a>, Refusal> {
  let all = <T as Selectable>::Selector::ALL;
  read_with(bytes, memory, |r, cx| {
    T::decode_partial_ref_single(r, &all, cx)
  })
}

fn owned<R: IntoOwnedShape<Groto, T>, T>(borrowed: &R) -> T {
  let context = Context::default();
  borrowed
    .to_owned_shape(&mut DecodeCx::new(&context))
    .unwrap()
}

/// No value of the unit tests grows when it is completed, so this has to be enough for each.
fn nothing() -> Budget {
  Budget::new(Limits::DEFAULT.with_element_memory(0))
}

/// `value` and `bytes` are the same in every shape: whole and in part, owned and borrowed.
#[track_caller]
pub(crate) fn same<T>(value: T, bytes: &[u8])
where
  T: Shape<Groto> + PartialEq + Debug + 'static,
{
  assert_eq!(written::<Single<T>, T>(&value), bytes);
  assert_eq!(read::<Single<T>, T>(bytes).as_ref(), Ok(&value));

  let part = read_part::<Single<T>, T::Partial>(bytes, 1 << 20).unwrap();
  assert_eq!(written_part::<Single<T>, T::Partial>(&part), bytes);
  assert_eq!(T::complete(part, &mut nothing()).as_ref(), Ok(&value));

  let borrowed = borrow::<T>(bytes, 1 << 20).unwrap();
  assert_eq!(written::<Single<T>, T::Ref<'_>>(&borrowed), bytes);
  assert_eq!(owned::<T::Ref<'_>, T>(&borrowed), value);

  let part = borrow_part::<T>(bytes, 1 << 20).unwrap();
  assert_eq!(written_part::<Single<T>, T::PartialRef<'_>>(&part), bytes);
  let part = owned::<T::PartialRef<'_>, T::Partial>(&part);
  assert_eq!(T::complete(part, &mut nothing()), Ok(value));
}

/// What the four decoders of `T` say to `bytes`, with so much memory for the elements: whole and in
/// part, owned, and then the same two borrowed.
pub(crate) fn refusals<T>(bytes: &[u8], memory: usize) -> [Option<Refusal>; 4]
where
  T: Shape<Groto> + 'static,
{
  [
    read_within::<Single<T>, T>(bytes, memory).err(),
    read_part::<Single<T>, <T as OwnedShape>::Partial>(bytes, memory).err(),
    borrow::<T>(bytes, memory).err(),
    borrow_part::<T>(bytes, memory).err(),
  ]
}

/// Every decoder of `T` refuses `bytes`, and all say the same.
#[track_caller]
pub(crate) fn refused<T>(bytes: &[u8]) -> Refusal
where
  T: Shape<Groto> + 'static,
{
  let all = refusals::<T>(bytes, 1 << 20);
  assert_eq!(all, [all[0]; 4]);
  all[0].unwrap()
}

/// An allocator of the system's memory that keeps a ledger. Each block has to come back once, with
/// the layout that it was asked for. It gives more than it is asked for, as an allocator may, and
/// can be told how often it gives at all.
pub(crate) struct Ledger {
  blocks: RefCell<Vec<(NonNull<u8>, Layout)>>,
  /// Whether something came back that was not out. No function of an allocator may unwind, so it is
  /// noted.
  wrong: Cell<bool>,
  asked: Cell<usize>,
  grants: Cell<usize>,
}

impl Ledger {
  /// What stands behind each block.
  const MORE: usize = 24;

  pub(crate) fn new() -> Self {
    Self::granting(usize::MAX)
  }

  /// It refuses every request behind the first `n`.
  pub(crate) fn granting(n: usize) -> Self {
    Self {
      // Room for its own entries is made here, so that it asks for none later.
      blocks: RefCell::new(Vec::with_capacity(1_024)),
      wrong: Cell::new(false),
      asked: Cell::new(0),
      grants: Cell::new(n),
    }
  }

  /// How often it was asked for a block.
  pub(crate) fn asked(&self) -> usize {
    self.asked.get()
  }

  /// How many bytes are out, by what was asked for.
  pub(crate) fn holds(&self) -> usize {
    self
      .blocks
      .borrow()
      .iter()
      .map(|(_, layout)| layout.size())
      .sum()
  }

  /// Whether everything came back, as it went out.
  pub(crate) fn is_even(&self) -> bool {
    self.blocks.borrow().is_empty() && !self.wrong.get()
  }

  fn real(layout: Layout) -> Result<Layout, AllocError> {
    let size = layout.size().checked_add(Self::MORE).ok_or(AllocError)?;
    Layout::from_size_align(size, layout.align()).map_err(|_| AllocError)
  }
}

#[allow(unsafe_code, reason = "the allocator of the tests")]
// SAFETY: each block is one of `Global`, which gives it back once: when it is found in the ledger,
// and then it is taken out of there. A block that is not found stays as it is.
unsafe impl Allocator for Ledger {
  fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
    self.asked.set(self.asked.get() + 1);
    let grants = self.grants.get().checked_sub(1).ok_or(AllocError)?;
    let block = Global.allocate(Self::real(layout)?)?;
    self.grants.set(grants);
    self.blocks.borrow_mut().push((block.cast(), layout));
    Ok(block)
  }

  unsafe fn deallocate(&self, block: NonNull<u8>, layout: Layout) {
    let mut blocks = self.blocks.borrow_mut();
    let found = blocks.iter().position(|out| *out == (block, layout));
    let (Some(found), Ok(real)) = (found, Self::real(layout)) else {
      self.wrong.set(true);
      return;
    };
    blocks.swap_remove(found);
    // SAFETY: the block is out, so `allocate` got it from `Global` for this layout, and nobody has
    // given it back.
    unsafe { Global.deallocate(block, real) };
  }
}
