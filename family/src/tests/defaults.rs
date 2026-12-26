//! Hand-derived wire vectors, four shapes, selectors, policies, generic nesting, and borrowed
//! input tests for fields with defaults (`OrdersArgs` and `BorrowedOrdersArgs`).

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
  shape::IntoOwnedShape,
};
use vitrina::Presence;

use super::{bytes, hex, under};
use crate::{
  orders_args::{
    BorrowedOrdersArgs, OrdersArgs, OrdersArgsIndex, OrdersArgsRef, OrdersArgsSelector,
    PartialOrdersArgs, PartialOrdersArgsRef,
  },
  page::{Page, PageRef, PartialPage, PartialPageRef},
};

#[test]
fn defaults_hand_derived_vectors_and_four_shapes() {
  let ctx = Context::default();
  let cx = &mut DecodeCx::<Groto>::new(&ctx);

  // Explicit default for `first` (10 -> zigzag 20 = 0x14 -> `08 14`) and explicit null for `size`
  // (`17 01 00`). The default is written as any value is, and so is the null.
  let default_and_null = OrdersArgs {
    first: 10,
    size: None,
  };
  let row_29 = hex("08 14 17 01 00");
  assert_eq!(bytes(&default_and_null, &ctx), row_29);

  let whole = decode::<OrdersArgs>(&row_29, &ctx).unwrap();
  let lent = decode::<OrdersArgsRef<'_>>(&row_29, &ctx).unwrap();
  let part =
    partial_decode::<PartialOrdersArgs, _>(&row_29, &OrdersArgsSelector::ALL, &ctx).unwrap();
  let lent_part =
    partial_decode::<PartialOrdersArgsRef<'_>, _>(&row_29, &OrdersArgsSelector::ALL, &ctx).unwrap();
  assert_eq!(whole, default_and_null);
  assert_eq!((lent.first(), lent.size()), (Some(10), Presence::Null));
  assert_eq!(
    part,
    PartialOrdersArgs {
      first: Some(10),
      size: Presence::Null,
    }
  );
  assert_eq!(
    (lent_part.first(), lent_part.size()),
    (Some(10), Presence::Null)
  );
  assert_eq!(bytes(&lent, &ctx), row_29);
  assert_eq!(bytes(&part, &ctx), row_29);
  assert_eq!(bytes(&lent_part, &ctx), row_29);
  assert_eq!(lent.to_owned_shape(cx).unwrap(), default_and_null);
  assert_eq!(lent_part.to_owned_shape(cx).unwrap(), part);
  let every = whole.clone().into_partial().unwrap();
  assert_eq!(every, part);
  assert_eq!(every.clone().complete().unwrap(), default_and_null);
  assert_eq!(OrdersArgs::try_from(every).unwrap(), default_and_null);

  // Empty body: neither field was sent.
  // - `OrdersArgs` takes both defaults: `{ first: 10, size: Some(20) }` and writes `08 14 10 14`.
  // - `OrdersArgsRef`, `PartialOrdersArgs`, and `PartialOrdersArgsRef` show what was sent
  //   (`None` / `Absent`) and re-encode empty so a downstream reader's own defaults count.
  // - `OrdersArgsRef::to_owned_shape` and `PartialOrdersArgs::complete` both apply the defaults.
  let both_defaults = OrdersArgs {
    first: 10,
    size: Some(20),
  };
  let both_wire = hex("08 14 10 14");
  assert_eq!(bytes(&both_defaults, &ctx), both_wire);

  let whole_empty = decode::<OrdersArgs>(&[], &ctx).unwrap();
  let lent_empty = decode::<OrdersArgsRef<'_>>(&[], &ctx).unwrap();
  let part_empty =
    partial_decode::<PartialOrdersArgs, _>(&[], &OrdersArgsSelector::ALL, &ctx).unwrap();
  let lent_part_empty =
    partial_decode::<PartialOrdersArgsRef<'_>, _>(&[], &OrdersArgsSelector::ALL, &ctx).unwrap();

  assert_eq!(whole_empty, both_defaults);
  assert_eq!(bytes(&whole_empty, &ctx), both_wire);

  assert_eq!(
    (lent_empty.first(), lent_empty.size()),
    (None, Presence::Absent)
  );
  assert_eq!(
    part_empty,
    PartialOrdersArgs {
      first: None,
      size: Presence::Absent,
    }
  );
  assert_eq!(
    (lent_part_empty.first(), lent_part_empty.size()),
    (None, Presence::Absent)
  );
  assert_eq!(bytes(&lent_empty, &ctx), &[]);
  assert_eq!(bytes(&part_empty, &ctx), &[]);
  assert_eq!(bytes(&lent_part_empty, &ctx), &[]);

  assert_eq!(lent_empty.to_owned_shape(cx).unwrap(), both_defaults);
  assert_eq!(part_empty.clone().complete().unwrap(), both_defaults);
  assert_eq!(lent_part_empty.to_owned_shape(cx).unwrap(), part_empty);

  // Only `first = -5` (`08 09`) sent: `size` takes default `Some(20)` on `OrdersArgs`, stays
  // `Absent` on the three other shapes.
  let only_first = hex("08 09");
  let w = decode::<OrdersArgs>(&only_first, &ctx).unwrap();
  assert_eq!(
    w,
    OrdersArgs {
      first: -5,
      size: Some(20),
    }
  );
  let l = decode::<OrdersArgsRef<'_>>(&only_first, &ctx).unwrap();
  assert_eq!((l.first(), l.size()), (Some(-5), Presence::Absent));
  assert_eq!(bytes(&l, &ctx), only_first);
  assert_eq!(l.to_owned_shape(cx).unwrap(), w);

  // Only `size = null` (`17 01 00`) sent: `first` takes default `10`, `size` is `None`.
  let only_null = hex("17 01 00");
  let w = decode::<OrdersArgs>(&only_null, &ctx).unwrap();
  assert_eq!(
    w,
    OrdersArgs {
      first: 10,
      size: None,
    }
  );
  let l = decode::<OrdersArgsRef<'_>>(&only_null, &ctx).unwrap();
  assert_eq!((l.first(), l.size()), (None, Presence::Null));
  assert_eq!(bytes(&l, &ctx), only_null);
  assert_eq!(l.to_owned_shape(cx).unwrap(), w);
}

#[test]
fn defaults_refusals_and_policies() {
  let ctx = Context::default();
  let only_first = OrdersArgsSelector::of(&[OrdersArgsIndex::First]);
  let only_size = OrdersArgsSelector::of(&[OrdersArgsIndex::Size]);

  // A `Null` record under non-null `first` (`0f 01 00`) is refused as `UnexpectedNull@0` across
  // all four shapes and all three duplicate policies.
  let first_null = hex("0f 01 00");
  for policy in [Refuse, LastWins, ProtobufMerge] {
    let pctx = under(policy);
    let expected = DecodeError::new(DecodeErrorKind::UnexpectedNull, 0);
    assert_eq!(decode::<OrdersArgs>(&first_null, &pctx), Err(expected));
    assert_eq!(
      decode::<OrdersArgsRef<'_>>(&first_null, &pctx).unwrap_err(),
      expected
    );
    assert_eq!(
      partial_decode::<PartialOrdersArgs, _>(&first_null, &OrdersArgsSelector::ALL, &pctx),
      Err(expected)
    );
    assert_eq!(
      partial_decode::<PartialOrdersArgs, _>(&first_null, &only_first, &pctx),
      Err(expected)
    );
    assert_eq!(
      partial_decode::<PartialOrdersArgsRef<'_>, _>(&first_null, &only_first, &pctx).unwrap_err(),
      expected
    );
  }

  // Form is checked before frame on `first`: `0f 01 01 00` gives `UnexpectedNull@0` when `first` is
  // read, and `InvalidExtension@2` when `first` is unselected and skipped.
  let bad_first_null = hex("0f 01 01 00");
  assert_eq!(
    decode::<OrdersArgs>(&bad_first_null, &ctx),
    Err(DecodeError::new(DecodeErrorKind::UnexpectedNull, 0))
  );
  assert_eq!(
    partial_decode::<PartialOrdersArgs, _>(&bad_first_null, &only_size, &ctx),
    Err(DecodeError::new(DecodeErrorKind::InvalidExtension, 2))
  );
  // When `first` is unselected, a well-formed `0f 01 00` is skipped while reading `size`.
  let skipped_null = hex("0f 01 00 10 05");
  assert_eq!(
    partial_decode::<PartialOrdersArgs, _>(&skipped_null, &only_size, &ctx),
    Ok(PartialOrdersArgs {
      first: None,
      size: Presence::Value(5),
    })
  );

  // Value then `Null` on non-null `first`: `UnexpectedNull@2` under ALL policies (form checked
  // before policy).
  let val_then_first_null = hex("08 02 0f 01 00");
  for policy in [Refuse, LastWins, ProtobufMerge] {
    assert_eq!(
      decode::<OrdersArgs>(&val_then_first_null, &under(policy)),
      Err(DecodeError::new(DecodeErrorKind::UnexpectedNull, 2))
    );
  }

  // Malformed `Null` on nullable `size` (`17 01 01 00`): `InvalidExtension@2` across all shapes.
  let bad_size_null = hex("17 01 01 00");
  assert_eq!(
    decode::<OrdersArgs>(&bad_size_null, &ctx),
    Err(DecodeError::new(DecodeErrorKind::InvalidExtension, 2))
  );
  assert_eq!(
    decode::<OrdersArgsRef<'_>>(&bad_size_null, &ctx).unwrap_err(),
    DecodeError::new(DecodeErrorKind::InvalidExtension, 2)
  );

  // `NullElement` on either field is `UnexpectedNullElement@0`.
  for body in [hex("0f 02 00"), hex("17 02 00")] {
    assert_eq!(
      decode::<OrdersArgs>(&body, &ctx),
      Err(DecodeError::new(DecodeErrorKind::UnexpectedNullElement, 0))
    );
  }

  // Duplicate policies on `size` (`Null` + value, value + `Null`, `Null` + `Null`).
  let clear_then_val = hex("17 01 00 10 05");
  assert_eq!(
    decode::<OrdersArgs>(&clear_then_val, &under(Refuse)),
    Err(DecodeError::new(DecodeErrorKind::DuplicateField, 3))
  );
  for policy in [LastWins, ProtobufMerge] {
    assert_eq!(
      decode::<OrdersArgs>(&clear_then_val, &under(policy))
        .unwrap()
        .size,
      Some(5)
    );
  }

  let val_then_clear = hex("10 05 17 01 00");
  assert_eq!(
    decode::<OrdersArgs>(&val_then_clear, &under(Refuse)),
    Err(DecodeError::new(DecodeErrorKind::DuplicateField, 2))
  );
  for policy in [LastWins, ProtobufMerge] {
    assert_eq!(
      decode::<OrdersArgs>(&val_then_clear, &under(policy))
        .unwrap()
        .size,
      None
    );
  }

  // `merge_body` under `ProtobufMerge`: body 1 omits both (taking defaults 10, Some(20)); body 2
  // sends `size = Null` (`17 01 00`), clearing `size` while keeping `first = 10`.
  let merge_ctx = under(ProtobufMerge);
  let mut cx = DecodeCx::<Groto>::new(&merge_ctx);
  let first_body = OrdersArgs::decode_body(&mut Reader::new(&[]), &mut cx).unwrap();
  assert_eq!(
    first_body,
    OrdersArgs {
      first: 10,
      size: Some(20),
    }
  );
  let merged = first_body
    .merge_body(&mut Reader::new(&hex("17 01 00")), &mut cx)
    .unwrap();
  assert_eq!(
    merged,
    OrdersArgs {
      first: 10,
      size: None,
    }
  );
}

#[test]
fn defaults_projection_narrow_generic_and_allocators() {
  let ctx = Context::default();
  let only_first = OrdersArgsSelector::of(&[OrdersArgsIndex::First]);
  let only_size = OrdersArgsSelector::of(&[OrdersArgsIndex::Size]);

  // Narrowing a `PartialOrdersArgs` drops `first` to `None` and `size: Presence::Null` to
  // `Presence::Absent`.
  let full_part = PartialOrdersArgs {
    first: Some(10),
    size: Presence::Null,
  };
  let kept_first = narrow(full_part.clone(), &OrdersArgsSelector::ALL, &only_first).unwrap();
  assert_eq!(
    kept_first,
    PartialOrdersArgs {
      first: Some(10),
      size: Presence::Absent,
    }
  );
  assert_eq!(bytes(&kept_first, &ctx), hex("08 14"));

  let kept_size = narrow(full_part.clone(), &OrdersArgsSelector::ALL, &only_size).unwrap();
  assert_eq!(
    kept_size,
    PartialOrdersArgs {
      first: None,
      size: Presence::Null,
    }
  );
  assert_eq!(bytes(&kept_size, &ctx), hex("17 01 00"));

  // Projection of `OrdersArgs` (which already took defaults) vs `OrdersArgsRef` (which did not).
  let empty_whole = decode::<OrdersArgs>(&[], &ctx).unwrap();
  let empty_lent = decode::<OrdersArgsRef<'_>>(&[], &ctx).unwrap();
  assert_eq!(
    bytes(&Projection::new(&empty_whole, &only_first), &ctx),
    hex("08 14")
  );
  assert_eq!(bytes(&Projection::new(&empty_lent, &only_first), &ctx), &[]);

  // Generic container `Page<OrdersArgs>`: nested empty `OrdersArgs` takes defaults on owned,
  // stays unsent on `PageRef` / `PartialPage`, and fills defaults on `to_owned_shape` / `complete`.
  // Tag 1 (`items`): packed list of 1 empty `OrdersArgs` (`0b 02 01 00`)
  // Tag 2 (`maybe`): empty `OrdersArgs` (`12 00`)
  // Tag 3 (`first`): `{ first: 10, size: null }` (`1a 05 08 14 17 01 00`)
  // Tag 4 (`feed`): empty packed list (`23 01 00`)
  let page_wire = hex("0b 02 01 00 12 00 1a 05 08 14 17 01 00 23 01 00");
  let page = decode::<Page<OrdersArgs>>(&page_wire, &ctx).unwrap();
  let expected_default = OrdersArgs {
    first: 10,
    size: Some(20),
  };
  let expected_null = OrdersArgs {
    first: 10,
    size: None,
  };
  assert_eq!(page.items, vec![expected_default.clone()]);
  assert_eq!(page.maybe, expected_default);
  assert_eq!(page.first, expected_null);
  assert!(page.feed.is_empty());

  let page_ref = decode::<PageRef<'_, OrdersArgs>>(&page_wire, &ctx).unwrap();
  assert_eq!(
    (page_ref.maybe().first(), page_ref.maybe().size()),
    (None, Presence::Absent)
  );
  assert_eq!(
    (page_ref.first().first(), page_ref.first().size()),
    (Some(10), Presence::Null)
  );
  assert_eq!(bytes(&page_ref, &ctx), page_wire);
  let owned_from_ref: Page<OrdersArgs> = page_ref
    .to_owned_shape(&mut DecodeCx::<Groto>::new(&ctx))
    .unwrap();
  assert_eq!(owned_from_ref, page);

  let part_page = partial_decode::<PartialPage<OrdersArgs>, _>(
    &page_wire,
    &<Page<OrdersArgs> as grost_proto::shape::Selectable>::Selector::ALL,
    &ctx,
  )
  .unwrap();
  assert_eq!(bytes(&part_page, &ctx), page_wire);
  assert_eq!(part_page.clone().complete().unwrap(), page);

  let part_page_ref = partial_decode::<PartialPageRef<'_, OrdersArgs>, _>(
    &page_wire,
    &<Page<OrdersArgs> as grost_proto::shape::Selectable>::Selector::ALL,
    &ctx,
  )
  .unwrap();
  assert_eq!(bytes(&part_page_ref, &ctx), page_wire);
  assert_eq!(
    part_page_ref
      .to_owned_shape(&mut DecodeCx::<Groto>::new(&ctx))
      .unwrap(),
    part_page
  );

  // Zero-budget & non-Global allocator (`&Box<Global>`): `OrdersArgs` owns no memory.
  let zero = Context::default()
    .with_common(Common::default().with_limits(Limits::DEFAULT.with_element_memory(0)));
  let arena = Box::new(Global);
  let in_arena = OrdersArgs::decode_in(&hex("08 14 17 01 00"), &zero, &arena).unwrap();
  assert_eq!(in_arena, expected_null);
  let ref_in_arena = decode_in::<OrdersArgsRef<'_>, _>(&[], &zero, &arena).unwrap();
  assert_eq!(
    ref_in_arena
      .to_owned_shape(&mut DecodeCx::<Groto, _>::new_in(&zero, &arena))
      .unwrap(),
    expected_default
  );
  let part_in_arena =
    partial_decode_in::<PartialOrdersArgs, _, _>(&[], &OrdersArgsSelector::ALL, &zero, &arena)
      .unwrap();
  assert_eq!(part_in_arena.complete_in(&arena).unwrap(), expected_default);
}

#[test]
fn borrowed_input_takes_defaults_directly() {
  let ctx = Context::default();

  // Empty body fills all four defaults, including borrowed `&'static str` defaults.
  let empty = decode::<BorrowedOrdersArgs<'_>>(&[], &ctx).unwrap();
  assert_eq!(
    empty,
    BorrowedOrdersArgs {
      first: 10,
      size: Some(20),
      after: "",
      cursor: Some("start"),
    }
  );
  // Writing it out emits every default value:
  // tag 1: `08 14`, tag 2: `10 14`, tag 3: `1a 00`, tag 4: `22 05 73 74 61 72 74`
  assert_eq!(
    to_vec(&empty, &ctx).unwrap(),
    hex("08 14 10 14 1a 00 22 05 73 74 61 72 74")
  );

  // Explicit nulls on nullable fields (`size`, `cursor`) and non-default borrowed `after`:
  let wire = hex("08 02 17 01 00 1a 02 61 62 27 01 00");
  let read = decode::<BorrowedOrdersArgs<'_>>(&wire, &ctx).unwrap();
  assert_eq!(
    read,
    BorrowedOrdersArgs {
      first: 1,
      size: None,
      after: "ab",
      cursor: None,
    }
  );
  assert_eq!(to_vec(&read, &ctx).unwrap(), wire);

  // `Null` record under non-null `first` (`0f 01 00`) or non-null `after` (`1f 01 00`) is
  // refused as `UnexpectedNull@0`.
  for bad in [hex("0f 01 00"), hex("1f 01 00")] {
    assert_eq!(
      decode::<BorrowedOrdersArgs<'_>>(&bad, &ctx),
      Err(DecodeError::new(DecodeErrorKind::UnexpectedNull, 0))
    );
  }
}
