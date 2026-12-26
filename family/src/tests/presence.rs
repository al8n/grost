//! Hand-derived wire vectors, four shapes, selectors, policies, and OOM sweeps for `Patch`
//! (`vitrina::Presence` fields).

use grost_proto::{
  alloc::Global,
  context::{
    Common, DecodeCx,
    DuplicateFieldPolicy::{LastWins, ProtobufMerge, Refuse},
  },
  error::{DecodeError, DecodeErrorKind},
  groto::{
    Context, DecodeBody, Groto, Projection, Reader, decode, decode_in, partial_decode,
    partial_decode_in, to_vec,
  },
  limits::Limits,
  narrow::narrow,
  shape::{IntoOwnedShape, Keep},
};
use packvec::Utf8Bytes;
use vitrina::Presence;

use super::{bytes, digits, hex, under};
use crate::{
  patch::{PartialPatch, PartialPatchRef, Patch, PatchIndex, PatchRef, PatchSelector},
  price::{PartialPrice, Price, PriceIndex, PriceSelector},
};

const LONG: &str = "a bio longer than thirty bytes so packvec allocates on the heap";

fn check_four_shapes(body: &[u8], sel: &PatchSelector, context: &Context) -> (Patch, PartialPatch) {
  let whole = decode::<Patch>(body, context).expect("whole");
  let lent = decode::<PatchRef<'_>>(body, context).expect("lent");
  let part = partial_decode::<PartialPatch, _>(body, sel, context).expect("part");
  let lent_part = partial_decode::<PartialPatchRef<'_>, _>(body, sel, context).expect("lent_part");
  let cx = &mut DecodeCx::<Groto>::new(context);

  assert_eq!(bytes(&whole, context), bytes(&lent, context));
  assert_eq!(lent.to_owned_shape(cx).unwrap(), whole);

  let projected = bytes(&Projection::new(&whole, sel), context);
  assert_eq!(bytes(&part, context), projected);
  assert_eq!(bytes(&lent_part, context), projected);
  assert_eq!(lent_part.to_owned_shape(cx).unwrap(), part);

  let every = whole.clone().into_partial().unwrap();
  assert_eq!(bytes(&every, context), bytes(&whole, context));
  assert_eq!(every.clone().complete().unwrap(), whole);
  assert_eq!(Patch::try_from(every).unwrap(), whole);

  (whole, part)
}

#[test]
fn presence_hand_derived_vectors_and_four_shapes() {
  let ctx = Context::default();

  // All absent -> empty body.
  let empty = Patch {
    count: Presence::Absent,
    bio: Presence::Absent,
    plain: None,
    price: Presence::Absent,
    marks: Presence::Absent,
  };
  assert_eq!(bytes(&empty, &ctx), &[]);
  let (decoded, _) = check_four_shapes(&[], &PatchSelector::ALL, &ctx);
  assert_eq!(decoded, empty);

  // Tag 7 cleared (`3f 01 00`) vs tag 7 streamed `[null]` (`3f 02 00`).
  let cleared_marks = Patch {
    marks: Presence::Null,
    ..empty.clone()
  };
  assert_eq!(bytes(&cleared_marks, &ctx), hex("3f 01 00"));
  let (decoded, _) = check_four_shapes(&hex("3f 01 00"), &PatchSelector::ALL, &ctx);
  assert_eq!(decoded, cleared_marks);

  let one_null_elem = Patch {
    marks: Presence::Value(vec![None]),
    ..empty.clone()
  };
  assert_eq!(bytes(&one_null_elem, &ctx), hex("3f 02 00"));
  let (decoded, _) = check_four_shapes(&hex("3f 02 00"), &PatchSelector::ALL, &ctx);
  assert_eq!(decoded, one_null_elem);

  // Empty list `Presence::Value(vec![])` writes packed empty `3b 01 00` (distinct from Absent/Null).
  let empty_marks = Patch {
    marks: Presence::Value(vec![]),
    ..empty.clone()
  };
  assert_eq!(bytes(&empty_marks, &ctx), hex("3b 01 00"));
  let (decoded, _) = check_four_shapes(&hex("3b 01 00"), &PatchSelector::ALL, &ctx);
  assert_eq!(decoded, empty_marks);

  // Mixed states across all fields:
  // tag 1 (`count`): `Null` -> `0f 01 00`
  // tag 2 (`bio`): `Value("hi")` -> `12 02 68 69`
  // tag 3 (`plain`): `Some(7)` -> `18 07`
  // tag 4 (`price`): `Value(Price { mantissa: 5, exponent: Some(2) })` -> `22 04 08 0a 10 02`
  // tag 7 (`marks`): `Value([Some(300), None])` -> `38 ac 02 3f 02 00`
  let full = Patch {
    count: Presence::Null,
    bio: Presence::Value(Utf8Bytes::from("hi")),
    plain: Some(7),
    price: Presence::Value(Price {
      mantissa: 5,
      exponent: Some(2),
    }),
    marks: Presence::Value(vec![Some(300), None]),
  };
  let expected = hex("0f 01 00 12 02 68 69 18 07 22 04 08 0a 10 02 38 ac 02 3f 02 00");
  assert_eq!(bytes(&full, &ctx), expected);

  // Partial selection: select `count` (which is `Null`), and only `price.mantissa`.
  let mut sel = PatchSelector::of(&[PatchIndex::Count]);
  sel
    .set_price(PriceSelector::of(&[PriceIndex::Mantissa]))
    .unwrap();
  let (decoded, part) = check_four_shapes(&expected, &sel, &ctx);
  assert_eq!(decoded, full);
  assert_eq!(
    part,
    PartialPatch {
      count: Presence::Null,
      bio: Presence::Absent,
      plain: None,
      price: Presence::Value(PartialPrice {
        mantissa: Some(5),
        exponent: None,
      }),
      marks: Presence::Absent,
    }
  );
  // Narrowing further to `price.mantissa` alone drops `count: Presence::Null` to `Presence::Absent`.
  let mut only_price = PatchSelector::NONE;
  only_price
    .set_price(PriceSelector::of(&[PriceIndex::Mantissa]))
    .unwrap();
  let narrowed = narrow(part.clone(), &sel, &only_price).unwrap();
  assert_eq!(narrowed.count, Presence::Absent);
  assert_eq!(narrowed.price, part.price);

  // Narrowing a `Presence::Null` message with a partial sub-selector keeps `Presence::Null`,
  // while deselecting the field clears it to `Presence::Absent`.
  let mut cleared_price = PartialPatch {
    price: Presence::Null,
    ..PartialPatch::default()
  };
  cleared_price.keep(&only_price).unwrap();
  assert_eq!(cleared_price.price, Presence::Null);
  assert_eq!(bytes(&cleared_price, &ctx), hex("27 01 00"));
  cleared_price.keep(&PatchSelector::NONE).unwrap();
  assert_eq!(cleared_price.price, Presence::Absent);
  assert_eq!(bytes(&cleared_price, &ctx), &[]);
}

#[test]
fn plain_nullable_ignores_null_record_while_presence_takes_it() {
  let ctx = Context::default();
  // Tag 3 (`plain: Option<u32>`) has no `presence`, so `1f 01 00` is an unknown field and skipped.
  let body = hex("1f 01 00 0f 01 00");
  let (decoded, _) = check_four_shapes(&body, &PatchSelector::ALL, &ctx);
  assert_eq!(decoded.plain, None);
  assert_eq!(decoded.count, Presence::Null);

  // A malformed `Null` on tag 3 (`1f 01 01 00`) is still refused during skip as `InvalidExtension`.
  assert_eq!(
    decode::<Patch>(&hex("1f 01 01 00"), &ctx),
    Err(DecodeError::new(DecodeErrorKind::InvalidExtension, 2))
  );
}

#[test]
fn presence_policies_and_merge_body() {
  // `Null` with a non-zero length on tag 1 -> `InvalidExtension@2`.
  for policy in [Refuse, LastWins, ProtobufMerge] {
    assert_eq!(
      decode::<Patch>(&hex("0f 01 01 00"), &under(policy)),
      Err(DecodeError::new(DecodeErrorKind::InvalidExtension, 2))
    );
  }

  // Cleared then value on tag 1: `DuplicateField@3` under `Refuse`, `Value(1)` under the others.
  let clear_then_val = hex("0f 01 00 08 01");
  assert_eq!(
    decode::<Patch>(&clear_then_val, &under(Refuse)),
    Err(DecodeError::new(DecodeErrorKind::DuplicateField, 3))
  );
  assert_eq!(
    decode::<PatchRef<'_>>(&clear_then_val, &under(Refuse)).unwrap_err(),
    DecodeError::new(DecodeErrorKind::DuplicateField, 3)
  );
  for policy in [LastWins, ProtobufMerge] {
    let p = decode::<Patch>(&clear_then_val, &under(policy)).unwrap();
    assert_eq!(p.count, Presence::Value(1));
    let r = decode::<PatchRef<'_>>(&clear_then_val, &under(policy)).unwrap();
    assert_eq!(r.count(), Presence::Value(1));
  }

  // Nested message `price` under `ProtobufMerge`:
  // 1) Value(mantissa=5), then Value(exponent=2) -> merged on owned, DuplicateField on borrowed.
  let two_prices = hex("22 02 08 0a 22 02 10 02");
  let merged = decode::<Patch>(&two_prices, &under(ProtobufMerge)).unwrap();
  assert_eq!(
    merged.price,
    Presence::Value(Price {
      mantissa: 5,
      exponent: Some(2),
    })
  );
  assert_eq!(
    decode::<PatchRef<'_>>(&two_prices, &under(ProtobufMerge)).unwrap_err(),
    DecodeError::new(DecodeErrorKind::DuplicateField, 4)
  );

  // 2) Value(mantissa=5, exponent=2), then Null -> cleared on BOTH owned and borrowed!
  let price_then_clear = hex("22 04 08 0a 10 02 27 01 00");
  assert_eq!(
    decode::<Patch>(&price_then_clear, &under(ProtobufMerge))
      .unwrap()
      .price,
    Presence::Null
  );
  assert!(
    decode::<PatchRef<'_>>(&price_then_clear, &under(ProtobufMerge))
      .unwrap()
      .price()
      .is_null()
  );

  // 3) Null, then Value(mantissa=5) -> starts fresh on BOTH owned and borrowed (not a merge!).
  let clear_then_price = hex("27 01 00 22 02 08 0a");
  assert_eq!(
    decode::<Patch>(&clear_then_price, &under(ProtobufMerge))
      .unwrap()
      .price,
    Presence::Value(Price {
      mantissa: 5,
      exponent: None,
    })
  );
  let r = decode::<PatchRef<'_>>(&clear_then_price, &under(ProtobufMerge)).unwrap();
  assert_eq!(
    r.price().map(|p| (p.mantissa(), p.exponent())),
    Presence::Value((5, None))
  );

  // `merge_body` across two bodies under `ProtobufMerge`:
  // Body 1 sets `bio = "a"`, `marks = [Some(1)]`, `count = Null`.
  // Body 2 clears `bio`, appends `None` to `marks`, and leaves `count` untouched (`Null` stays!).
  let body1 = hex("0f 01 00 12 01 61 38 01");
  let body2 = hex("17 01 00 3f 02 00");
  let ctx = under(ProtobufMerge);
  let mut cx = DecodeCx::<Groto>::new(&ctx);
  let first = Patch::decode_body(&mut Reader::new(&body1), &mut cx).unwrap();
  let combined = first.merge_body(&mut Reader::new(&body2), &mut cx).unwrap();
  assert_eq!(combined.count, Presence::Null);
  assert_eq!(combined.bio, Presence::Null);
  assert_eq!(combined.marks, Presence::Value(vec![Some(1), None]));
  assert_eq!(digits(&bytes(&combined, &ctx)), "0f010017010038013f0200");
}

#[test]
fn presence_zero_budget_and_cross_allocator() {
  let ctx = Context::default();
  let zero_budget = Context::default()
    .with_common(Common::default().with_limits(Limits::DEFAULT.with_element_memory(0)));

  // `Absent` and `Null` across every field charge 0 bytes and succeed under a 0-byte budget.
  let all_null = hex("0f 01 00 17 01 00 27 01 00 3f 01 00");
  for body in [&[][..], &all_null] {
    let owned = decode::<Patch>(body, &zero_budget).unwrap();
    let lent = decode::<PatchRef<'_>>(body, &zero_budget).unwrap();
    assert_eq!(to_vec(&owned, &ctx).unwrap(), body);
    assert_eq!(to_vec(&lent, &ctx).unwrap(), body);
  }

  // Decode into a separate allocator handle, partial decode, and copy across allocators into `Global`.
  let heavy = Patch {
    count: Presence::Null,
    bio: Presence::Value(Utf8Bytes::copy_from_str(LONG)),
    plain: Some(9),
    price: Presence::Value(Price {
      mantissa: -42,
      exponent: Some(3),
    }),
    marks: Presence::Value(vec![Some(1), None, Some(300)]),
  };
  let wire = to_vec(&heavy, &ctx).unwrap();

  let arena = Box::new(Global);
  let owned_in = decode_in::<Patch<&Box<Global>>, _>(&wire, &ctx, &arena).unwrap();
  assert_eq!(to_vec(&owned_in, &ctx).unwrap(), wire);

  let sel = PatchSelector::ALL;
  let part_in =
    partial_decode_in::<PartialPatch<&Box<Global>>, _, _>(&wire, &sel, &ctx, &arena).unwrap();
  assert_eq!(to_vec(&part_in, &ctx).unwrap(), wire);
  let completed_in = part_in.complete_in(&arena).unwrap();
  assert_eq!(to_vec(&completed_in, &ctx).unwrap(), wire);

  let lent_in = decode_in::<PatchRef<'_, &Box<Global>>, _>(&wire, &ctx, &arena).unwrap();
  let copied: Patch<Global> = lent_in
    .to_owned_shape(&mut DecodeCx::<Groto>::new(&ctx))
    .unwrap();
  assert_eq!(copied, heavy);

  let lent_part_in =
    partial_decode_in::<PartialPatchRef<'_, &Box<Global>>, _, _>(&wire, &sel, &ctx, &arena)
      .unwrap();
  let copied_part: PartialPatch<Global> = lent_part_in
    .to_owned_shape(&mut DecodeCx::<Groto>::new(&ctx))
    .unwrap();
  assert_eq!(to_vec(&copied_part, &ctx).unwrap(), wire);
}
