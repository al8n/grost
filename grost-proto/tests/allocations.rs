//! What is allocated, as an allocator counts it: nothing for a list whose head lies, and nothing
//! before the budget has allowed it, be it for a value that is read or for one that is completed.
#![cfg(any(feature = "std", feature = "alloc"))]

use std::{
  alloc::{GlobalAlloc, Layout, System},
  cell::Cell,
  hint::black_box,
  rc::Rc,
};

use grost_proto::{
  codec::{Decode, Encode},
  context::{Common, DecodeCx, SizeCx, WriteCx},
  error::{CompleteError, DecodeError, DecodeErrorKind, Edited, Incomplete},
  groto::{Context, Groto, Out, Reader},
  limits::{Budget, Limits},
  shape::{Encodable, Keep, Never, OwnedShape, Selectable, Shape},
};

struct Counting;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

thread_local! {
  /// How often this thread has allocated, and how many bytes. The test harness has threads of its
  /// own. A constant that needs no drop is there without an allocation.
  static ALLOCATED: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

fn count(bytes: usize) {
  // At the end of a thread there may be nothing to count with.
  let _ = ALLOCATED.try_with(|allocated| {
    let (times, sum) = allocated.get();
    allocated.set((times + 1, sum + bytes));
  });
}

// SAFETY: every call goes to `System` as it came, and counting touches no memory but the counter.
unsafe impl GlobalAlloc for Counting {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    count(layout.size());
    // SAFETY: the caller keeps the contract of `alloc`, which is the same.
    unsafe { System.alloc(layout) }
  }

  unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
    count(layout.size());
    // SAFETY: the caller keeps the contract of `alloc_zeroed`, which is the same.
    unsafe { System.alloc_zeroed(layout) }
  }

  unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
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

  fn into_partial(self) -> PartialRow {
    PartialRow { id: Some(self.id) }
  }

  fn into_partial_value(self) -> Option<PartialRow> {
    Some(self.into_partial())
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

  fn into_partial(self) -> PartialLack {
    PartialLack {
      a: self.a.into_partial_value(),
    }
  }

  fn into_partial_value(self) -> Option<PartialLack> {
    Some(self.into_partial())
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
  T: OwnedShape<Partial: Clone> + PartialEq + std::fmt::Debug,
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

  fn into_partial(self) -> PartialSix {
    PartialSix {
      numbers: self.numbers.map(Some),
    }
  }

  fn into_partial_value(self) -> Option<PartialSix> {
    Some(self.into_partial())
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
  let list = vec![six.clone().into_partial(); COUNT];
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
