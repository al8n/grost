//! What is allocated, as an allocator counts it: nothing for a list whose head lies, and nothing
//! before the budget has allowed it, be it for a value that is read or for one that is completed.
#![cfg(any(feature = "std", feature = "alloc"))]

use std::{
  alloc::{GlobalAlloc, Layout, System},
  any::type_name,
  borrow::Cow,
  cell::Cell,
  collections::{BTreeMap, BTreeSet},
  hint::black_box,
  rc::Rc,
};

use grost_proto::{
  codec::{Decode, Encode},
  context::{Common, DecodeCx, SizeCx, WriteCx},
  error::{CompleteError, DecodeError, DecodeErrorKind, Edited, Incomplete},
  groto::{Body, Context, Groto, Out, Reader, encoding::Fixed32, selector::decode},
  limits::{Budget, Limits},
  marker::{BytesMarker, MapMarker, NullMarker, ScalarMarker, SetMarker, StringMarker, Wire},
  shape::{Complete, Encodable, Keep, Never, OwnedShape, Selectable, Shape},
};
use packvec::{
  Bytes, BytesMut, Utf8Bytes, Utf8BytesMut, Utf8Vec, Utf8VecMut, WritableSize,
  typenum::{U0, U16, U24, U32, U64},
};

struct Counting;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

thread_local! {
  /// How often this thread has allocated, and how many bytes. The test harness has threads of its
  /// own. A constant that needs no drop is there without an allocation.
  static ALLOCATED: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
  /// Whether this thread gets no memory.
  static REFUSED: Cell<bool> = const { Cell::new(false) };
}

fn refusing() -> bool {
  REFUSED.try_with(Cell::get).unwrap_or(false)
}

fn count(bytes: usize) {
  // At the end of a thread there may be nothing to count with.
  let _ = ALLOCATED.try_with(|allocated| {
    let (times, sum) = allocated.get();
    allocated.set((times + 1, sum + bytes));
  });
}

// SAFETY: every call goes to `System` as it came, or is answered by a null, which says that there is no
// memory and leaves a block that was to grow as it is. Counting touches no memory but the counter.
unsafe impl GlobalAlloc for Counting {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    if refusing() {
      return std::ptr::null_mut();
    }
    count(layout.size());
    // SAFETY: the caller keeps the contract of `alloc`, which is the same.
    unsafe { System.alloc(layout) }
  }

  unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
    if refusing() {
      return std::ptr::null_mut();
    }
    count(layout.size());
    // SAFETY: the caller keeps the contract of `alloc_zeroed`, which is the same.
    unsafe { System.alloc_zeroed(layout) }
  }

  unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
    if refusing() {
      return std::ptr::null_mut();
    }
    count(size);
    // SAFETY: the caller keeps the contract of `realloc`, which is the same.
    unsafe { System.realloc(block, layout, size) }
  }

  unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
    // SAFETY: the caller keeps the contract of `dealloc`, which is the same.
    unsafe { System.dealloc(block, layout) }
  }
}

/// What `f` gives, and how often and how much it allocated.
fn counted<T>(f: impl FnOnce() -> T) -> (T, (usize, usize)) {
  ALLOCATED.set((0, 0));
  // Without `black_box` an optimised build may leave an allocation out that nobody looks at.
  let value = black_box(f());
  (value, ALLOCATED.get())
}

fn budget(memory: usize) -> Budget {
  Budget::new(Limits::DEFAULT.with_element_memory(memory))
}

fn within(memory: usize) -> Context {
  let limits = Limits::DEFAULT.with_element_memory(memory);
  Context::default().with_common(Common::default().with_limits(limits))
}

fn read<T: Shape<Groto>>(bytes: &[u8], context: &Context) -> Result<T, DecodeError> {
  <T as Decode<'_, Groto, <T as Encodable<Groto>>::Single>>::decode(
    &mut Reader::new(bytes),
    &mut DecodeCx::new(context),
  )
}

/// Neither the owned decoder of `T` nor the borrowed one allocates before it refuses.
#[track_caller]
fn costs_nothing<T: Shape<Groto>>(bytes: &[u8]) {
  let context = Context::default();
  let (owned, allocated) = counted(|| read::<T>(bytes, &context).err());
  assert!(owned.is_some());
  assert_eq!(allocated, (0, 0));
  let (borrowed, allocated) =
    counted(|| T::decode_ref(&mut Reader::new(bytes), &mut DecodeCx::new(&context)).err());
  assert_eq!(borrowed, owned);
  assert_eq!(allocated, (0, 0));
}

#[test]
fn a_count_that_lies_costs_nothing() {
  // The counter counts.
  assert_eq!(counted(|| Vec::<u8>::with_capacity(7)).1, (1, 7));

  for bytes in [
    &[0x06, 0x03, 0x01, 1, 0, 0, 0][..],
    &[0x06, 0x03, 0x02, 0, 0, 0, 0],
    &[0x01, 0x01],
    &[0x05, 0x80, 0x80, 0x80, 0x80, 0x40],
    &[0x05, 0xff, 0xff, 0xff, 0xff, 0x1f],
  ] {
    costs_nothing::<Vec<Option<u32>>>(bytes);
    costs_nothing::<Vec<Option<String>>>(bytes);
  }
  for bytes in [
    &[0x05, 0x02, 1, 0, 0, 0][..],
    &[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f],
    &[0x05, 0x80, 0x80, 0x80, 0x80, 0x04],
    &[0x06, 0x01, 1, 0, 0, 0, 0],
    &[0x80, 0x80, 0x80, 0x80, 0x10],
    &[0x04, 0x00],
    &[0x00],
  ] {
    costs_nothing::<Vec<u32>>(bytes);
  }
  costs_nothing::<Vec<String>>(&[0x02, 0x03, 0x00]);

  for bytes in [
    &[0x05, 0x02, 1, b'a', 1, b'b'][..],
    &[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f],
    &[0x09, 0x01, 1, b'a', 1, 0, 0, 0, 0, 0],
    &[0x07, 0x01, 6, b'a', 1, 0, 0, 0],
  ] {
    costs_nothing::<BTreeMap<String, u32>>(bytes);
  }
  costs_nothing::<BTreeMap<String, String>>(&[0x04, 0x02, 1, b'a', 0]);
  costs_nothing::<BTreeMap<String, Option<u32>>>(&[0x01, 0x01]);
  costs_nothing::<BTreeSet<u32>>(&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f]);
  costs_nothing::<[u32; 4]>(&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f]);
  costs_nothing::<Box<[u32]>>(&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f]);
  costs_nothing::<Rc<[u32]>>(&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f]);
  #[cfg(target_has_atomic = "ptr")]
  costs_nothing::<std::sync::Arc<[u32]>>(&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f]);
  #[cfg(feature = "std")]
  {
    costs_nothing::<std::collections::HashMap<String, u32>>(&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f]);
    costs_nothing::<std::collections::HashSet<u32>>(&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f]);
  }
  #[cfg(feature = "arrayvec_0_7")]
  costs_nothing::<arrayvec_0_7::ArrayVec<u32, 4>>(&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f]);
  #[cfg(feature = "smallvec_1")]
  costs_nothing::<smallvec_1::SmallVec<[u32; 4]>>(&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f]);
  #[cfg(all(feature = "indexmap_2", feature = "std"))]
  {
    costs_nothing::<indexmap_2::IndexMap<String, u32>>(&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f]);
    costs_nothing::<indexmap_2::IndexSet<u32>>(&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f]);
  }
  #[cfg(all(feature = "triomphe_0_1", target_has_atomic = "ptr"))]
  costs_nothing::<triomphe_0_1::Arc<[u32]>>(&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f]);
}

#[test]
fn the_budget_is_asked_first() {
  // A thousand numbers.
  let mut bytes = vec![0xa2, 0x1f, 0xe8, 0x07];
  bytes.resize(4_004, 0);

  let context = within(3_999);
  let (refused, allocated) = counted(|| read::<Vec<u32>>(&bytes, &context).err());
  assert_eq!(
    refused,
    Some(DecodeError::new(DecodeErrorKind::MemoryLimit, 2))
  );
  assert_eq!(allocated, (0, 0));

  let context = within(4_000);
  let (list, allocated) = counted(|| read::<Vec<u32>>(&bytes, &context).unwrap());
  assert_eq!(list.len(), 1_000);
  assert_eq!(allocated, (1, 4_000));

  let context = within(0);
  let (view, allocated) = counted(|| {
    <Vec<u32> as Shape<Groto>>::decode_ref(&mut Reader::new(&bytes), &mut DecodeCx::new(&context))
      .unwrap()
  });
  assert_eq!(view.len(), 1_000);
  assert_eq!(allocated, (0, 0));
}

/// A missing field takes nothing in the input, and in a pointer it takes memory.
#[test]
fn a_missing_pointer() {
  type Field = Box<Option<u32>>;
  let size = size_of::<Option<u32>>();

  let (missing, allocated) = counted(|| Field::absent(&mut budget(size)));
  assert_eq!(missing, Ok(Some(Box::new(None))));
  assert_eq!(allocated, (1, size));

  let (refused, allocated) = counted(|| Field::absent(&mut budget(size - 1)));
  assert_eq!(refused, Err(CompleteError::MemoryLimit));
  assert_eq!(allocated, (0, 0));
}

/// An `Rc` takes room for two counters beside its value, and pays for it.
#[test]
fn a_shared_pointer_pays_for_its_counters() {
  let cost = size_of::<([usize; 2], u8)>();
  let (read_back, allocated) = counted(|| read::<Rc<u8>>(&[7], &within(cost)));
  assert_eq!(read_back, Ok(Rc::new(7)));
  assert_eq!(allocated, (1, cost));
  let (refused, allocated) = counted(|| read::<Rc<u8>>(&[7], &within(cost - 1)).err());
  assert_eq!(
    refused,
    Some(DecodeError::new(DecodeErrorKind::MemoryLimit, 0))
  );
  assert_eq!(allocated, (0, 0));

  // Between the two shapes the counters stay as many as they were.
  let (whole, _) = counted(|| <Rc<u8>>::complete(Rc::new(7), &mut budget(0)));
  assert_eq!(whole, Ok(Rc::new(7)));
}

/// A message by hand, as a generator would write it. The format does not know its `cache`.
#[derive(Debug, Clone, PartialEq)]
struct Row {
  id: u32,
  cache: [u8; 1_024],
}

#[derive(Debug, Clone, PartialEq)]
struct PartialRow {
  id: Option<u32>,
}

impl Selectable for Row {
  type Selector = ();
  type Null = Never;
}

impl Keep<()> for PartialRow {
  fn keep(&mut self, _: &()) -> Result<(), Edited> {
    Ok(())
  }
}

impl OwnedShape for Row {
  type Partial = PartialRow;
  type PartialValue = PartialRow;
}

impl Complete for Row {
  fn into_partial(self, _: &mut Budget) -> Result<PartialRow, CompleteError> {
    Ok(PartialRow { id: Some(self.id) })
  }

  fn into_partial_value(self, budget: &mut Budget) -> Result<Option<PartialRow>, CompleteError> {
    self.into_partial(budget).map(Some)
  }

  fn complete(partial: PartialRow, budget: &mut Budget) -> Result<Self, CompleteError> {
    let id = match partial.id {
      Some(id) => u32::complete_value(id, budget)?,
      None => u32::absent(budget)?.ok_or(Incomplete::new("Row.id"))?,
    };
    Ok(Self {
      id,
      cache: [0; 1_024],
    })
  }

  fn complete_value(partial: PartialRow, budget: &mut Budget) -> Result<Self, CompleteError> {
    Self::complete(partial, budget)
  }
}

/// A message whose one field is a pointer to what may be null.
#[derive(Debug, Clone, PartialEq)]
struct Lack {
  a: Box<Option<u32>>,
}

#[derive(Debug, Clone, PartialEq)]
struct PartialLack {
  a: Option<Box<u32>>,
}

impl Selectable for Lack {
  type Selector = ();
  type Null = Never;
}

impl Keep<()> for PartialLack {
  fn keep(&mut self, _: &()) -> Result<(), Edited> {
    Ok(())
  }
}

impl OwnedShape for Lack {
  type Partial = PartialLack;
  type PartialValue = PartialLack;
}

impl Complete for Lack {
  fn into_partial(self, budget: &mut Budget) -> Result<PartialLack, CompleteError> {
    Ok(PartialLack {
      a: self.a.into_partial_value(budget)?,
    })
  }

  fn into_partial_value(self, budget: &mut Budget) -> Result<Option<PartialLack>, CompleteError> {
    self.into_partial(budget).map(Some)
  }

  fn complete(partial: PartialLack, budget: &mut Budget) -> Result<Self, CompleteError> {
    let a = match partial.a {
      Some(a) => <Box<Option<u32>>>::complete_value(a, budget)?,
      None => <Box<Option<u32>>>::absent(budget)?.ok_or(Incomplete::new("Lack.a"))?,
    };
    Ok(Self { a })
  }

  fn complete_value(partial: PartialLack, budget: &mut Budget) -> Result<Self, CompleteError> {
    Self::complete(partial, budget)
  }
}

/// `cost` completes the `partial` value, and nothing is left of it. One byte less does not.
#[track_caller]
fn completing_costs<T>(partial: &T::Partial, whole: &T, cost: usize)
where
  T: Complete<Partial: Clone> + PartialEq + std::fmt::Debug,
{
  let mut all = budget(cost);
  assert_eq!(T::complete(partial.clone(), &mut all).as_ref(), Ok(whole));
  assert_eq!(all, budget(0));
  assert_eq!(
    T::complete(partial.clone(), &mut budget(cost - 1)),
    Err(CompleteError::MemoryLimit)
  );

  // One budget serves two values.
  let mut twice = budget(2 * cost - 1);
  assert_eq!(T::complete(partial.clone(), &mut twice).as_ref(), Ok(whole));
  assert_eq!(
    T::complete(partial.clone(), &mut twice),
    Err(CompleteError::MemoryLimit)
  );
}

/// What is charged is by how much a value grows, whether something was missing or not.
#[test]
fn what_completing_costs() {
  const COUNT: usize = 1_000;

  // Nothing is missing, and the whole is far larger.
  let row = Row {
    id: 7,
    cache: [0; 1_024],
  };
  let growth = COUNT * (size_of::<Row>() - size_of::<PartialRow>());
  let partial = vec![PartialRow { id: Some(7) }; COUNT];
  completing_costs::<Vec<Row>>(&partial, &vec![row.clone(); COUNT], growth);
  let boxed: Vec<Box<PartialRow>> = partial.iter().cloned().map(Box::new).collect();
  completing_costs::<Vec<Box<Row>>>(&boxed, &vec![Box::new(row); COUNT], growth);

  // The list is charged before it is made, at once and exactly.
  let list = partial.clone();
  let (refused, allocated) = counted(|| <Vec<Row>>::complete(list, &mut budget(growth - 1)).err());
  assert_eq!(refused, Some(CompleteError::MemoryLimit));
  assert_eq!(allocated, (0, 0));
  let (list, allocated) = counted(|| <Vec<Row>>::complete(partial, &mut budget(growth)));
  assert_eq!(list.unwrap().len(), COUNT);
  assert_eq!(allocated, (1, COUNT * size_of::<Row>()));

  // Each row lacks its pointer, and is as large as it was.
  let inside = size_of::<Option<u32>>();
  let partial = vec![PartialLack { a: None }; COUNT];
  let whole = vec![Lack { a: Box::new(None) }; COUNT];
  completing_costs::<Vec<Lack>>(&partial, &whole, COUNT * inside);

  // One allocation for each pointer that is paid for. The list itself can take one more.
  let list = partial.clone();
  let mut short = budget(COUNT * inside - 1);
  let (refused, (times, _)) = counted(|| <Vec<Lack>>::complete(list, &mut short).err());
  assert_eq!(refused, Some(CompleteError::MemoryLimit));
  assert!((COUNT - 1..=COUNT).contains(&times), "{times}");
  let mut enough = budget(COUNT * inside);
  let (list, (times, _)) = counted(|| <Vec<Lack>>::complete(partial, &mut enough));
  assert_eq!(list.unwrap(), whole);
  assert!((COUNT..=COUNT + 1).contains(&times), "{times}");
}

/// Six numbers and a skipped field, which is aligned to more than they are.
#[derive(Debug, Clone, PartialEq)]
struct Six {
  numbers: [u8; 6],
  cache: u16,
}

#[derive(Debug, Clone, PartialEq)]
struct PartialSix {
  numbers: [Option<u8>; 6],
}

impl Selectable for Six {
  type Selector = ();
  type Null = Never;
}

impl Keep<()> for PartialSix {
  fn keep(&mut self, _: &()) -> Result<(), Edited> {
    Ok(())
  }
}

impl OwnedShape for Six {
  type Partial = PartialSix;
  type PartialValue = PartialSix;
}

impl Complete for Six {
  fn into_partial(self, _: &mut Budget) -> Result<PartialSix, CompleteError> {
    Ok(PartialSix {
      numbers: self.numbers.map(Some),
    })
  }

  fn into_partial_value(self, budget: &mut Budget) -> Result<Option<PartialSix>, CompleteError> {
    self.into_partial(budget).map(Some)
  }

  fn complete(partial: PartialSix, _: &mut Budget) -> Result<Self, CompleteError> {
    let mut numbers = [0; 6];
    for (number, given) in numbers.iter_mut().zip(partial.numbers) {
      *number = given.ok_or(Incomplete::new("Six.numbers"))?;
    }
    Ok(Self { numbers, cache: 0 })
  }

  fn complete_value(partial: PartialSix, budget: &mut Budget) -> Result<Self, CompleteError> {
    Self::complete(partial, budget)
  }
}

/// A list is completed in the memory of the partial one, or in room for exactly its elements.
#[test]
fn where_a_list_is_completed() {
  const COUNT: usize = 1_000;

  let list = vec![7_u32; COUNT];
  let (whole, allocated) = counted(|| <Vec<u32>>::complete(list, &mut budget(0)));
  assert_eq!(whole.unwrap(), [7; COUNT]);
  assert_eq!(allocated, (0, 0));

  // The whole is smaller, and an allocator does not take its memory back with another alignment.
  assert!(size_of::<Six>() < size_of::<PartialSix>());
  assert!(align_of::<Six>() > align_of::<PartialSix>());
  let six = Six {
    numbers: [1, 2, 3, 4, 5, 6],
    cache: 0,
  };
  let part = six.clone().into_partial(&mut budget(0)).unwrap();
  let list = vec![part; COUNT];
  let (whole, allocated) = counted(|| <Vec<Six>>::complete(list, &mut budget(0)));
  assert_eq!(whole.unwrap(), vec![six; COUNT]);
  assert_eq!(allocated, (1, COUNT * size_of::<Six>()));
}

#[test]
fn a_row_that_lacks_its_id() {
  let refused = Row::complete(PartialRow { id: None }, &mut Budget::default()).unwrap_err();
  assert_eq!(
    refused,
    CompleteError::Incomplete(Incomplete::new("Row.id"))
  );
  assert_eq!(
    refused.to_string(),
    "the field `Row.id` is missing, and it may not be null"
  );
}

/// Up to 16 lengths are kept without an allocation.
#[test]
fn a_small_value_is_written_without_an_allocation() {
  type List = Vec<Vec<u32>>;
  type Marker = <List as Encodable<Groto>>::Single;

  let context = Context::default();
  let write = |list: &List| {
    let mut memory = [0; 256];
    let mut sizes = SizeCx::new(&context);
    let len = <List as Encode<Groto, Marker>>::encoded_len(list, &mut sizes);
    let mut cx = WriteCx::after(sizes).unwrap();
    let mut out = Out::new(&mut memory[..len]);
    <List as Encode<Groto, Marker>>::encode(list, &mut out, &mut cx).unwrap();
    cx.finish().unwrap();
  };
  let list = vec![vec![7]; 15];
  assert_eq!(counted(|| write(&list)).1, (0, 0));
  let list = vec![vec![7]; 16];
  assert_eq!(counted(|| write(&list)).1.0, 1);
}

/// How `count` keys come.
#[derive(Debug, Clone, Copy)]
enum Order {
  Up,
  Down,
  /// From both ends in turn.
  Ends,
}

impl Order {
  fn keys(self, count: u32) -> Vec<u32> {
    (0..count)
      .map(|i| match self {
        Self::Up => i,
        Self::Down => count - 1 - i,
        Self::Ends if i.is_multiple_of(2) => i / 2,
        Self::Ends => count - 1 - i / 2,
      })
      .collect()
  }
}

/// The bytes of `list` under `M`.
fn written<M: Wire<Groto>, T: Encode<Groto, M>>(list: &T) -> Vec<u8> {
  let context = Context::default();
  let mut sizes = SizeCx::new(&context);
  let mut memory = vec![0; list.encoded_len(&mut sizes)];
  let mut cx = WriteCx::after(sizes).unwrap();
  list.encode(&mut Out::new(&mut memory), &mut cx).unwrap();
  cx.finish().unwrap();
  memory
}

/// Reading `bytes` as a `T` is refused with one byte less than it asks the allocator for, and it is
/// done with twice as much.
#[track_caller]
fn pays_for_what_it_takes<M, T>(bytes: &[u8], what: &str)
where
  M: Wire<Groto>,
  T: for<'de> Decode<'de, Groto, M>,
{
  let read = |context: &Context| {
    T::decode(&mut Reader::new(bytes), &mut DecodeCx::new(context)).map_err(|error| error.kind())
  };
  let context = Context::default();
  let (value, (_, taken)) = counted(|| read(&context));
  assert!(value.is_ok(), "{what}");

  let context = within(taken - 1);
  assert_eq!(
    read(&context).err(),
    Some(DecodeErrorKind::MemoryLimit),
    "{what}: it takes {taken}"
  );
  let context = within(2 * taken);
  assert!(read(&context).is_ok(), "{what}: it takes {taken}");
}

/// A handle of `T` allocates nothing for a value of up to `inline` bytes, which stands in it, and pays
/// for what it takes for a longer one.
#[track_caller]
fn a_handle_pays<M, T>(inline: usize)
where
  M: Wire<Groto>,
  T: for<'de> Decode<'de, Groto, M>,
{
  for len in 0..=200 {
    // A text and a string of bytes are the same on the wire.
    let bytes = written::<BytesMarker, _>(&vec![b'a'; len]);
    let what = format!("{}, {len} bytes", type_name::<T>());
    if len > inline {
      pays_for_what_it_takes::<M, T>(&bytes, &what);
      continue;
    }
    let context = within(0);
    let (value, allocated) =
      counted(|| T::decode(&mut Reader::new(&bytes), &mut DecodeCx::new(&context)));
    assert!(value.is_ok(), "{what}");
    assert_eq!(allocated, (0, 0), "{what}");
  }
}

fn handles_pay<S: WritableSize<u8>>() {
  a_handle_pays::<StringMarker, Utf8Vec<S>>(Utf8Vec::<S>::INLINE_CAPACITY);
  a_handle_pays::<StringMarker, Utf8VecMut<S>>(Utf8VecMut::<S>::INLINE_CAPACITY);
  a_handle_pays::<BytesMarker, packvec::Vec<u8, S>>(packvec::Vec::<u8, S>::INLINE_CAPACITY);
  a_handle_pays::<BytesMarker, packvec::VecMut<u8, S>>(packvec::VecMut::<u8, S>::INLINE_CAPACITY);
}

#[test]
fn what_a_handle_pays() {
  handles_pay::<U0>();
  handles_pay::<U16>();
  handles_pay::<U24>();
  handles_pay::<U32>();
  handles_pay::<U64>();
}

/// Reading a `T` of 100 bytes from an allocator that gives nothing is an error, and no end of the process.
#[track_caller]
fn copy_is_refused<M, T>()
where
  M: Wire<Groto>,
  T: for<'de> Decode<'de, Groto, M>,
{
  let bytes = written::<BytesMarker, _>(&vec![b'a'; 100]);
  let context = Context::default();
  REFUSED.set(true);
  let error = T::decode(&mut Reader::new(&bytes), &mut DecodeCx::new(&context)).err();
  REFUSED.set(false);
  assert_eq!(
    error,
    Some(DecodeError::new(DecodeErrorKind::OutOfMemory, 0)),
    "{}",
    type_name::<T>()
  );
}

#[test]
fn a_refused_copy() {
  copy_is_refused::<StringMarker, Utf8Bytes>();
  copy_is_refused::<StringMarker, Utf8BytesMut>();
  copy_is_refused::<StringMarker, String>();
  copy_is_refused::<StringMarker, Cow<'static, str>>();
  copy_is_refused::<StringMarker, Box<str>>();
  copy_is_refused::<BytesMarker, Bytes>();
  copy_is_refused::<BytesMarker, BytesMut>();
  copy_is_refused::<BytesMarker, Vec<u8>>();
  copy_is_refused::<BytesMarker, Box<[u8]>>();
  copy_is_refused::<BytesMarker, Cow<'static, [u8]>>();
  #[cfg(feature = "smallvec_1")]
  copy_is_refused::<BytesMarker, smallvec_1::SmallVec<[u8; 4]>>();
  #[cfg(all(feature = "triomphe_0_1", target_has_atomic = "ptr"))]
  {
    copy_is_refused::<StringMarker, triomphe_0_1::Arc<str>>();
    copy_is_refused::<BytesMarker, triomphe_0_1::Arc<[u8]>>();
  }
}

#[cfg(feature = "std")]
#[test]
fn a_hash_table_pays_for_its_buckets() {
  use std::collections::{HashMap, HashSet};

  use grost_proto::groto::encoding::Fixed8;

  type Key = ScalarMarker<u32, Fixed32>;
  type Byte = ScalarMarker<u8, Fixed8>;
  type Value = NullMarker<Key>;

  for count in (1..=40_u32).chain([300]) {
    let what = format!("{count} entries");
    let keys: Vec<u32> = (0..count).collect();

    let bytes = written::<SetMarker<Key>, _>(&keys);
    pays_for_what_it_takes::<SetMarker<Key>, HashSet<u32>>(&bytes, &what);

    if count <= 255 {
      let byte_keys: Vec<u8> = (0..count as u8).collect();
      let bytes = written::<SetMarker<Byte>, _>(&byte_keys);
      pays_for_what_it_takes::<SetMarker<Byte>, HashSet<u8>>(&bytes, &what);
    }

    let entries: Vec<(u32, u32)> = keys.iter().map(|&key| (key, key)).collect();
    let bytes = written::<MapMarker<Key, Key>, _>(&entries);
    pays_for_what_it_takes::<MapMarker<Key, Key>, HashMap<u32, u32>>(&bytes, &what);

    let entries: Vec<(String, Option<u32>)> = keys
      .iter()
      .map(|&key| (format!("{key:03}"), (!key.is_multiple_of(3)).then_some(key)))
      .collect();
    let bytes = written::<MapMarker<StringMarker, Value>, _>(&entries);
    pays_for_what_it_takes::<MapMarker<StringMarker, Value>, HashMap<String, Option<u32>>>(
      &bytes, &what,
    );
  }
}

#[cfg(feature = "std")]
#[test]
fn completing_a_hash_map() {
  use std::collections::HashMap;

  let row = |id| Row {
    id,
    cache: [0; 1_024],
  };
  let partial_row = |id| PartialRow { id: Some(id) };
  fn map_of<V>(count: u32, value: impl Fn(u32) -> V) -> HashMap<u32, V> {
    let mut map = HashMap::with_capacity(count as usize);
    for key in 0..count {
      map.insert(key, value(key));
    }
    map
  }

  let (whole, (_, wide)) = counted(|| map_of(10, row));
  let (partial, (_, narrow)) = counted(|| map_of(10, partial_row));
  completing_costs::<HashMap<u32, Row>>(&partial, &whole, wide - narrow);

  let (_, (_, reserved)) = counted(|| map_of(300, row));
  let partial = map_of(300, partial_row);
  let (whole, (times, completed)) =
    counted(|| <HashMap<u32, Row>>::complete(partial, &mut budget(usize::MAX)));
  assert_eq!(whole.unwrap().len(), 300);
  assert_eq!(times, 1);
  assert_eq!(completed, reserved);
}

#[cfg(all(feature = "indexmap_2", feature = "std"))]
#[test]
fn an_index_map_pays_for_its_storage() {
  use indexmap_2::{IndexMap, IndexSet};

  type Key = ScalarMarker<u32, Fixed32>;
  type Value = NullMarker<Key>;

  for count in (1..=40_u32).chain([300]) {
    let what = format!("{count} entries");
    let keys: Vec<u32> = (0..count).collect();

    let bytes = written::<SetMarker<Key>, _>(&keys);
    pays_for_what_it_takes::<SetMarker<Key>, IndexSet<u32>>(&bytes, &what);

    let entries: Vec<(u32, u32)> = keys.iter().map(|&key| (key, key)).collect();
    let bytes = written::<MapMarker<Key, Key>, _>(&entries);
    pays_for_what_it_takes::<MapMarker<Key, Key>, IndexMap<u32, u32>>(&bytes, &what);

    let entries: Vec<(String, Option<u32>)> = keys
      .iter()
      .map(|&key| (format!("{key:03}"), (!key.is_multiple_of(3)).then_some(key)))
      .collect();
    let bytes = written::<MapMarker<StringMarker, Value>, _>(&entries);
    pays_for_what_it_takes::<MapMarker<StringMarker, Value>, IndexMap<String, Option<u32>>>(
      &bytes, &what,
    );
  }
}

#[cfg(all(feature = "indexmap_2", feature = "std"))]
#[test]
fn completing_an_index_map() {
  use indexmap_2::IndexMap;

  let row = |id| Row {
    id,
    cache: [0; 1_024],
  };
  let partial_row = |id| PartialRow { id: Some(id) };
  fn map_of<V>(count: u32, value: impl Fn(u32) -> V) -> IndexMap<u32, V> {
    let mut map = IndexMap::with_capacity(count as usize);
    for key in 0..count {
      map.insert(key, value(key));
    }
    map
  }

  let (whole, (_, wide)) = counted(|| map_of(10, row));
  let (partial, (_, narrow)) = counted(|| map_of(10, partial_row));
  completing_costs::<IndexMap<u32, Row>>(&partial, &whole, wide - narrow);

  let (_, (_, reserved)) = counted(|| map_of(300, row));
  let partial = map_of(300, partial_row);
  let (whole, (_, completed)) =
    counted(|| <IndexMap<u32, Row>>::complete(partial, &mut budget(usize::MAX)));
  assert_eq!(whole.unwrap().len(), 300);
  assert_eq!(completed, reserved);
}

#[test]
fn slices_and_inline_containers_pay_for_what_they_take() {
  use grost_proto::marker::ListMarker;

  type U32List = ListMarker<ScalarMarker<u32, Fixed32>>;

  // `[u32; 4]` allocates nothing.
  let four = written::<U32List, _>(&[1_u32, 2, 3, 4]);
  let (arr, allocated) = counted(|| read::<[u32; 4]>(&four, &within(0)));
  assert_eq!(arr, Ok([1, 2, 3, 4]));
  assert_eq!(allocated, (0, 0));

  // `Box<[u32]>`, `Rc<[u32]>`, `Arc<[u32]>` under `ListMarker` and `BytesMarker`.
  for count in [1_usize, 4, 15, 40] {
    let what = format!("{count} items");
    let items: Vec<u32> = (0..count as u32).collect();
    let list_bytes = written::<U32List, _>(&items);
    pays_for_what_it_takes::<U32List, Box<[u32]>>(&list_bytes, &what);
    pays_for_what_it_takes::<U32List, Rc<[u32]>>(&list_bytes, &what);
    #[cfg(target_has_atomic = "ptr")]
    pays_for_what_it_takes::<U32List, std::sync::Arc<[u32]>>(&list_bytes, &what);

    let raw = written::<BytesMarker, _>(&vec![b'x'; count]);
    pays_for_what_it_takes::<BytesMarker, Box<[u8]>>(&raw, &what);
    pays_for_what_it_takes::<BytesMarker, Rc<[u8]>>(&raw, &what);
    #[cfg(target_has_atomic = "ptr")]
    pays_for_what_it_takes::<BytesMarker, std::sync::Arc<[u8]>>(&raw, &what);
  }

  #[cfg(feature = "arrayvec_0_7")]
  {
    use arrayvec_0_7::ArrayVec;

    let (av, allocated) = counted(|| read::<ArrayVec<u32, 4>>(&four, &within(0)));
    assert_eq!(av.unwrap().as_slice(), &[1, 2, 3, 4]);
    assert_eq!(allocated, (0, 0));
  }

  #[cfg(feature = "smallvec_1")]
  {
    use smallvec_1::SmallVec;

    for count in 0..=20_usize {
      let items: Vec<u32> = (0..count as u32).collect();
      let list_bytes = written::<U32List, _>(&items);
      let what = format!("SmallVec<[u32; 4]> len {count}");
      if count <= 4 {
        let (sv, allocated) = counted(|| read::<SmallVec<[u32; 4]>>(&list_bytes, &within(0)));
        assert_eq!(sv.unwrap().as_slice(), items.as_slice(), "{what}");
        assert_eq!(allocated, (0, 0), "{what}");
      } else {
        pays_for_what_it_takes::<U32List, SmallVec<[u32; 4]>>(&list_bytes, &what);
      }
    }
  }

  #[cfg(all(feature = "triomphe_0_1", target_has_atomic = "ptr"))]
  {
    use triomphe_0_1::Arc as TriompheArc;

    let cost = size_of::<(usize, u8)>();
    let (val, allocated) = counted(|| read::<TriompheArc<u8>>(&[7], &within(cost)));
    assert_eq!(val, Ok(TriompheArc::new(7)));
    assert_eq!(allocated, (1, cost));
    let (refused, allocated) = counted(|| read::<TriompheArc<u8>>(&[7], &within(cost - 1)).err());
    assert_eq!(
      refused,
      Some(DecodeError::new(DecodeErrorKind::MemoryLimit, 0))
    );
    assert_eq!(allocated, (0, 0));

    for count in [0_usize, 1, 5, 17, 40] {
      let what = format!("triomphe len {count}");
      let raw = written::<BytesMarker, _>(&vec![b'a'; count]);
      pays_for_what_it_takes::<StringMarker, TriompheArc<str>>(&raw, &what);
      pays_for_what_it_takes::<BytesMarker, TriompheArc<[u8]>>(&raw, &what);

      let items: Vec<u32> = (0..count as u32).collect();
      let list_bytes = written::<U32List, _>(&items);
      pays_for_what_it_takes::<U32List, TriompheArc<[u32]>>(&list_bytes, &what);
    }
  }
}

/// The numbers that `tree::memory` says are what std's nodes take.
#[test]
fn a_tree_pays_for_its_nodes() {
  type Key = ScalarMarker<u32, Fixed32>;
  type Value = NullMarker<Key>;
  for count in (1..=40).chain([300]) {
    for order in [Order::Up, Order::Down, Order::Ends] {
      let what = format!("{count} entries, {order:?}");
      let keys = order.keys(count);

      let bytes = written::<SetMarker<Key>, _>(&keys);
      pays_for_what_it_takes::<SetMarker<Key>, BTreeSet<u32>>(&bytes, &what);

      let entries: Vec<(u32, u32)> = keys.iter().map(|&key| (key, key)).collect();
      let bytes = written::<MapMarker<Key, Key>, _>(&entries);
      pays_for_what_it_takes::<MapMarker<Key, Key>, BTreeMap<u32, u32>>(&bytes, &what);

      let entries: Vec<(String, Option<u32>)> = keys
        .iter()
        .map(|&key| (format!("{key:03}"), (!key.is_multiple_of(3)).then_some(key)))
        .collect();
      let bytes = written::<MapMarker<StringMarker, Value>, _>(&entries);
      pays_for_what_it_takes::<MapMarker<StringMarker, Value>, BTreeMap<String, Option<u32>>>(
        &bytes, &what,
      );
    }
  }
}

/// `count` entries, each put into the tree by itself.
fn tree_of<V>(count: u32, value: impl Fn(u32) -> V) -> BTreeMap<u32, V> {
  let mut map = BTreeMap::new();
  for key in 0..count {
    map.insert(key, value(key));
  }
  map
}

/// A map pays for what its nodes grow by when its values are completed.
#[test]
fn completing_a_map() {
  let row = |id| Row {
    id,
    cache: [0; 1_024],
  };
  let partial_row = |id| PartialRow { id: Some(id) };

  // Ten entries stand in one node.
  let (whole, (_, wide)) = counted(|| tree_of(10, row));
  let (partial, (_, narrow)) = counted(|| tree_of(10, partial_row));
  completing_costs::<BTreeMap<u32, Row>>(&partial, &whole, wide - narrow);

  // It inserts them one by one, and gathers them in no list on the way.
  let (_, (_, inserted)) = counted(|| tree_of(300, row));
  let partial = tree_of(300, partial_row);
  let (whole, (_, completed)) =
    counted(|| <BTreeMap<u32, Row>>::complete(partial, &mut budget(usize::MAX)));
  assert_eq!(whole.unwrap().len(), 300);
  assert_eq!(completed, inserted);
}

/// A message of one record.
struct Text(&'static [u8]);

impl Body for Text {
  fn body_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
    self.0.len()
  }

  fn encode_body(
    &self,
    out: &mut Out<'_>,
    _: &mut WriteCx<'_, Groto>,
  ) -> Result<(), grost_proto::error::EncodeError> {
    out.put(self.0)
  }
}

#[test]
fn a_message_in_a_vector_is_one_allocation() {
  let context = Context::default();
  let message = Text(&[0x12, 0x02, b'h', b'i']);
  let (bytes, (times, _)) = counted(|| grost_proto::groto::to_vec(&message, &context));
  assert_eq!((bytes.unwrap().as_slice(), times), (message.0, 1));
}

grost_proto::message_selector! {
  /// Of a message whose fourth and fifth fields hold others of its kind.
  tagged CommentSelector [; A] CommentIndex 1 {
    id want_id set_id set_id_in: () = Id 0,
    text want_text set_text set_text_in: () = Text 1,
    marks want_marks set_marks set_marks_in: () = Marks 2,
    replies want_replies set_replies set_replies_in: CommentSelector<A> = Replies 3,
    quoted want_quoted set_quoted set_quoted_in: CommentSelector<A> = Quoted 4,
  }
}

/// A selector that is known whole takes no memory for a report. Otherwise the report is one buffer, and
/// each room that it makes is charged before it is made.
#[test]
fn what_a_report_costs() {
  let read = |input: &[u8], memory| decode::<CommentSelector>(input, &within(memory));
  let refused = |at| Some(DecodeError::new(DecodeErrorKind::MemoryLimit, at));

  // Two fields, and one with a selector of its own, which stands behind a pointer.
  const SIZE: usize = size_of::<CommentSelector>();
  let (known, allocated) = counted(|| read(&[0x4d, 0x04, 0x04], SIZE).unwrap());
  assert!(known.1.is_none());
  assert_eq!(allocated, (1, SIZE));

  // A selector is copied first, and its rows go in front of it. The buffer has room for 4 bytes, and
  // then for all that the limit allows.
  let small = [0x85, 0x20, 0x02, 0x45, 0x01, 0x02];
  let ((_, unknown), allocated) = counted(|| read(&small, 6).unwrap());
  assert_eq!(unknown.as_bytes(), [0x81, 0x20, 0x01, 0x45, 0x01, 0x02]);
  assert_eq!(allocated, (2, 10));

  // The places below `PLACES`, by their names. Miri gives the address of a local to no other one, and
  // on a 32-bit target a walk over a million places runs out of them.
  const PLACES: usize = if cfg!(miri) { 1_000 } else { 1_000_000 };
  let mut named = vec![0xff; PLACES / 7 + 1];
  named[0] = 0xfe;
  named[PLACES / 7] = (2 << (PLACES % 7)) - 1;
  let ((sel, unknown), allocated) = counted(|| read(&named, named.len()).unwrap());
  assert!(sel.contains(CommentIndex::Quoted) && sel != CommentSelector::ALL);
  assert_eq!(unknown.as_bytes().len(), named.len());
  assert_eq!(allocated, (1, named.len()));
  assert_eq!(read(&named, named.len() - 1).err(), refused(0));

  // A row that nobody knows, below as many levels as there can be. It is shorter under Miri, for the
  // same reason.
  const ROW: usize = if cfg!(miri) { 3_000 } else { 300_000 };
  let mut deep = [0x41, 0x01].repeat(100);
  deep.extend([0xc0]);
  deep.extend([0x80; ROW - 2]);
  deep.push(0x01);
  let cost = 100 * SIZE + 200 + ROW;
  assert_eq!(deep.len(), 200 + ROW);
  let (_, unknown) = read(&deep, cost).unwrap();
  assert_eq!(unknown.as_bytes(), deep);
  // The rows of the outermost selector go in last.
  assert_eq!(read(&deep, cost - 1).err(), refused(0));
}
