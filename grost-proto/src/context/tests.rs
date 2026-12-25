use super::*;
use crate::groto::{Context, Groto};

/// Measures nested contents: `width` of them on each of `depth` levels, each one byte longer than
/// what stands in it.
#[cfg(any(feature = "std", feature = "alloc"))]
fn nested(cx: &mut SizeCx<'_, Groto>, depth: usize, width: usize) -> usize {
  cx.measure(|cx| {
    let mut len = 1;
    if depth > 1 {
      for _ in 0..width {
        len += nested(cx, depth - 1, width);
      }
    }
    len
  })
}

#[cfg(any(feature = "std", feature = "alloc"))]
fn expect(cx: &mut WriteCx<'_, Groto>, depth: usize, width: usize) -> u32 {
  let len = cx.next_length().unwrap().unwrap();
  let mut inside = 1;
  if depth > 1 {
    for _ in 0..width {
      inside += expect(cx, depth - 1, width);
    }
  }
  assert_eq!(len, inside);
  len
}

/// A length stands in front of those inside it, and the seventeenth is kept as the others are.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn lengths_come_back_in_order() {
  let context = Context::default();
  for (depth, width) in [(1, 0), (3, 1), (2, 14), (2, 15), (2, 16), (17, 1), (4, 3)] {
    for mut sizes in [
      SizeCx::<Groto>::new(&context),
      SizeCx::<Groto>::new_in(&context, &Global),
    ] {
      nested(&mut sizes, depth, width);
      let mut cx = WriteCx::after(sizes).unwrap();
      expect(&mut cx, depth, width);
      assert_eq!(cx.next_length(), Err(EncodeError::SizeMismatch));
      cx.finish().unwrap();
    }
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn a_length_that_is_left() {
  let context = Context::default();
  let mut sizes = SizeCx::<Groto>::new(&context);
  sizes.measure(|_| 1);
  let cx = WriteCx::after(sizes).unwrap();
  assert_eq!(cx.finish(), Err(EncodeError::SizeMismatch));
}

/// `usize::MAX` is a sum that did not fit, on every target.
#[test]
fn a_length_of_more_than_32_bits() {
  let context = Context::default();
  let mut sizes = SizeCx::<Groto>::new(&context);
  sizes.measure(|cx| cx.measure(|_| usize::MAX).saturating_add(1));
  assert_eq!(WriteCx::after(sizes).err(), Some(EncodeError::TooLong));
}

#[cfg(target_pointer_width = "64")]
#[test]
fn a_length_of_32_bits() {
  let context = Context::default();
  for (len, fits) in [(u32::MAX as usize, true), (1 << 32, false)] {
    let mut sizes = SizeCx::<Groto>::new(&context);
    sizes.measure(|_| len);
    assert_eq!(WriteCx::after(sizes).is_ok(), fits);
  }
}

/// Whoever holds the context by `&mut` can put another one in its place.
#[test]
fn a_context_that_is_replaced() {
  let context = Context::default();
  let mut sizes = SizeCx::<Groto>::new(&context);
  sizes.measure(|cx| {
    *cx = SizeCx::new(&context);
    7
  });
  WriteCx::after(sizes).unwrap().finish().unwrap();
}

#[test]
fn without_a_first_pass() {
  let context = Context::default();
  let mut cx = WriteCx::<Groto>::new(&context);
  assert_eq!(cx.next_length(), Ok(None));
  cx.finish().unwrap();
}

#[test]
fn the_budget_is_that_of_the_limits() {
  let limits = Limits::DEFAULT.with_element_memory(10);
  let context = Context::default().with_common(Common::default().with_limits(limits));
  assert_eq!(context.common().limits(), limits);
  let mut cx = DecodeCx::<Groto>::new(&context);
  cx.budget().charge_elements(5, 2, 0).unwrap();
  assert!(cx.budget().charge_elements(1, 1, 0).is_err());
}

/// The levels of what is read are given back, whatever became of it.
#[test]
fn one_value_inside_another() {
  let refused = DecodeError::new(crate::error::DecodeErrorKind::DepthLimit, 7);
  let limits = Limits::DEFAULT.with_depth(1);
  let context = Context::default().with_common(Common::default().with_limits(limits));
  let mut cx = DecodeCx::<Groto>::new(&context);
  let inside = cx.deeper::<u8, _>(0, |cx| {
    assert_eq!(cx.deeper::<u8, ()>(7, |_| unreachable!()), Err(refused));
    Ok(1)
  });
  assert_eq!(inside, Ok(1));
  let other = DecodeError::new(crate::error::DecodeErrorKind::UnexpectedEnd, 3);
  assert_eq!(cx.deeper::<u8, ()>(0, |_| Err(other)), Err(other));
  assert_eq!(cx.budget(), &Budget::new(limits));
}

/// A user who sets nothing has the strict reader.
#[test]
fn the_policies() {
  let common = Common::default();
  assert_eq!(common.duplicates(), DuplicateFieldPolicy::Refuse);
  let both = Flags::ERR_ON_DUPLICATED_KEYS | Flags::ERR_ON_DUPLICATED_MAP_KEYS;
  assert_eq!(common.flags(), both);

  let lenient = common
    .with_duplicates(DuplicateFieldPolicy::LastWins)
    .without_flag(Flags::ERR_ON_DUPLICATED_KEYS);
  assert_eq!(lenient.duplicates(), DuplicateFieldPolicy::LastWins);
  assert_eq!(lenient.flags(), Flags::ERR_ON_DUPLICATED_MAP_KEYS);
  assert_eq!(lenient.limits(), common.limits());

  let neither = lenient.without_flag(Flags::ERR_ON_DUPLICATED_MAP_KEYS);
  assert_eq!(neither.flags(), Flags::empty());
  let one = neither.with_flag(Flags::ERR_ON_DUPLICATED_KEYS);
  assert_eq!(one.flags(), Flags::ERR_ON_DUPLICATED_KEYS);
}
