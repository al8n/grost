use super::*;

/// The bytes of a list of `u32`, each in four bytes.
fn le(numbers: &[u32]) -> Vec<u8> {
  numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
}
fn all<E: NumberItem + Clone>(view: &Numbers<'_, E>) -> Vec<E> {
  view.iter().collect()
}
/// `get` and `iter` agree at every place, and the end is where `len` says.
fn agree<E: NumberItem + Clone + PartialEq + core::fmt::Debug>(view: &Numbers<'_, E>) {
  let got: Vec<E> = (0..view.len()).map(|i| view.get(i).unwrap()).collect();
  assert_eq!(got, all(view));
  assert_eq!(view.get(view.len()), None);
  assert_eq!(view.is_empty(), view.len() == 0);
}

#[test]
fn fixed() {
  let bytes = le(&[5, 0]);
  let view = Numbers::<Option<u32>>::packed(Layout::Fixed, 2, Some(&[0b01]), &bytes);
  assert_eq!(
    (view.get(0), view.get(1), view.get(2)),
    (Some(Some(5)), Some(None), None)
  );
  assert!(view.is_indexed());
  agree(&view);
  let bytes = le(&[1, 2, 3]);
  let view = Numbers::<u32>::packed(Layout::Fixed, 3, None, &bytes);
  assert_eq!(all(&view), [1, 2, 3]);
  agree(&view);
  let bytes = [0, 0, 0xc0, 0x3f];
  let view = Numbers::<f32>::packed(Layout::Fixed, 1, None, &bytes);
  assert_eq!(all(&view), [1.5]);
}

#[test]
fn varint() {
  let view = Numbers::<u32>::packed(
    Layout::Varint { zigzag: false },
    2,
    None,
    &[0x01, 0xac, 0x02],
  );
  assert_eq!(all(&view), [1, 300]);
  assert!(!view.is_indexed());
  assert_eq!(view.try_as_slice(), None);
  assert_eq!(view.try_as_input_slice(), None);
  agree(&view);
  // A null has a zero in the values, whatever their form.
  let view = Numbers::<Option<u32>>::packed(
    Layout::Varint { zigzag: false },
    3,
    Some(&[0b101]),
    &[0x01, 0x00, 0xac, 0x02],
  );
  assert_eq!(all(&view), [Some(1), None, Some(300)]);
  agree(&view);
  let bytes = [0x09, 0xd8, 0x04, 0x01];
  let view = Numbers::<i32>::packed(Layout::Varint { zigzag: true }, 3, None, &bytes);
  assert_eq!(all(&view), [-5, 300, -1]);
  let view = Numbers::<i64>::packed(Layout::Varint { zigzag: true }, 3, None, &bytes);
  assert_eq!(all(&view), [-5, 300, -1]);
}

#[test]
fn collected() {
  let mut view = Numbers::<Option<u32>>::collected(vec![Some(300), None]);
  view.push(Some(1));
  assert_eq!(all(&view), [Some(300), None, Some(1)]);
  assert!(view.is_indexed());
  agree(&view);
  assert_eq!(
    Numbers::<u32>::collected(vec![1, 2]).try_as_slice(),
    Some(&[1, 2][..])
  );
  // A packed list that something is added to is collected first.
  let bytes = le(&[5, 0]);
  let mut view = Numbers::<Option<u32>>::packed(Layout::Fixed, 2, Some(&[0b01]), &bytes);
  view.push(Some(7));
  assert_eq!(all(&view), [Some(5), None, Some(7)]);
  agree(&view);
}

#[test]
fn caller() {
  const OWN: Numbers<'static, u32> = Numbers::from_slice(&[7, 8]);
  let view = OWN;
  assert_eq!(all(&view), [7, 8]);
  assert!(view.is_indexed());
  assert_eq!(view.try_as_slice(), Some(&[7, 8][..]));
  assert_eq!(view.try_as_input_slice(), Some(&[7, 8][..]));
  agree(&view);
}

#[test]
fn slices_at_every_offset() {
  let buffer: [u8; 48] = core::array::from_fn(|i| i as u8);
  let mut slices = 0;
  for at in 0..16 {
    let values = &buffer[at..at + 16];
    let view = Numbers::<u64>::packed(Layout::Fixed, 2, None, values);
    let want = [&values[..8], &values[8..]].map(|b| u64::from_le_bytes(b.try_into().unwrap()));
    assert_eq!(all(&view), want);
    if let Some(slice) = view.try_as_slice() {
      assert_eq!(slice, want);
      slices += 1;
    }
  }
  let aligned = if cfg!(target_endian = "big") {
    0
  } else {
    16 / align_of::<u64>()
  };
  assert_eq!(slices, aligned);
}

/// The slice stays when the view is gone.
fn from_the_input(values: &[u8]) -> Option<&[u32]> {
  Numbers::<u32>::packed(Layout::Fixed, values.len() / 4, None, values).try_as_input_slice()
}
#[test]
fn the_inputs_own_slice() {
  #[repr(align(4))]
  struct Aligned([u8; 8]);
  let input = Aligned([1, 0, 0, 0, 2, 0, 0, 0]);
  let want: Option<&[u32]> = if cfg!(target_endian = "little") {
    Some(&[1, 2])
  } else {
    None
  };
  assert_eq!(from_the_input(&input.0), want);
  assert_eq!(from_the_input(&input.0[1..5]), None);
  assert_eq!(
    Numbers::<u32>::collected(vec![1]).try_as_input_slice(),
    None
  );
}

#[test]
fn parts() {
  let bytes = le(&[5, 0, 7]);
  let view = Numbers::<Option<u32>>::packed(Layout::Fixed, 3, Some(&[0b101]), &bytes);
  let (bitmap, dense) = view.parts().unwrap();
  assert_eq!(bitmap, Some(&[0b101][..]));
  assert_eq!(all(&dense), [5, 0, 7]);
  agree(&dense);
  let view = Numbers::<Option<u32>>::packed(Layout::Fixed, 3, None, &bytes);
  assert_eq!(view.parts().unwrap().0, None);
  assert!(
    Numbers::<Option<u32>>::collected(vec![None])
      .parts()
      .is_none()
  );
  assert!(
    Numbers::<Option<u32>>::from_slice(&[None])
      .parts()
      .is_none()
  );
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Id(u64);
impl Number for Id {
  type Raw = u64;
  fn from_raw(raw: u64) -> Option<Self> {
    Some(Id(raw))
  }
}
#[test]
fn a_newtype() {
  let bytes = [1u64, 0].map(u64::to_le_bytes).concat();
  let varints = [1, 0];
  let whole = [Id(1), Id(0)];
  let holed = [Some(Id(1)), None];
  for view in [
    Numbers::packed(Layout::Fixed, 2, None, &bytes),
    Numbers::packed(Layout::Varint { zigzag: false }, 2, None, &varints),
    Numbers::collected(whole.to_vec()),
    Numbers::from_slice(&whole),
  ] {
    assert_eq!(all(&view), whole);
    agree(&view);
  }
  for view in [
    Numbers::packed(Layout::Fixed, 2, Some(&[0b01]), &bytes),
    Numbers::packed(Layout::Varint { zigzag: false }, 2, Some(&[0b01]), &varints),
    Numbers::collected(holed.to_vec()),
    Numbers::from_slice(&holed),
  ] {
    assert_eq!(all(&view), holed);
    agree(&view);
  }
}

/// Decoding refuses such a list. If one is made all the same, a zero is no number, and it moves no
/// other.
#[test]
fn a_refusing_number() {
  let of = |n| NonZeroU32::new(n).unwrap();
  let bytes = le(&[5, 0, 7]);
  for view in [
    Numbers::<NonZeroU32>::packed(Layout::Fixed, 3, None, &bytes),
    Numbers::packed(Layout::Varint { zigzag: false }, 3, None, &[5, 0, 7]),
  ] {
    assert_eq!(
      (view.get(0), view.get(1), view.get(2)),
      (Some(of(5)), None, Some(of(7)))
    );
    assert_eq!(all(&view), [of(5), of(7)]);
  }
  // Under a null the zero is right.
  let view = Numbers::<Option<NonZeroU32>>::packed(Layout::Fixed, 3, Some(&[0b101]), &bytes);
  assert_eq!(all(&view), [Some(of(5)), None, Some(of(7))]);
  let view = Numbers::<bool>::packed(Layout::Fixed, 3, None, &[1, 2, 0]);
  assert_eq!(
    (view.get(0), view.get(1), view.get(2)),
    (Some(true), None, Some(false))
  );
}
