//! A box from any allocator, with an answer where there is no memory.
//!
//! The stable `Box::new_in` ends the process there. std has functions that answer,
//! `Box::try_new_in` and `Box::try_new_uninit_in`, and they are not stable yet. So the one block of
//! `unsafe` in this file does what the second of them does. When that one is stable, call it in
//! [`room`], and the block goes.
//!
//! The file needs nothing but `core` and `Box`, and can be read, and taken over, by itself.
//!
//! # Why it is sound
//!
//! `Box::from_raw_in(raw, alloc)` asks that `raw` "must point to a block of memory allocated by
//! `alloc`", and for the rest it names the section "Memory layout" in the docs of `Box`. In
//! [`room`] the pointee is a `MaybeUninit<T>`.
//!
//! **Where a `T` has a size,** that section asks for three things:
//! 1. *"the size of the pointee … is non-zero"*. A `MaybeUninit<T>` has the size of a `T`, and the
//!    other case has a branch of its own.
//! 2. *"the `Layout::for_value` of the pointee fits the memory block"*. The docs of `Allocator` say
//!    what that is:
//!    - The block is *currently allocated* by the allocator of the box. `allocate` gave it, when it
//!      was called on `alloc`, and then `alloc` moves into the box. "Moving … an allocator does not
//!      change what the allocator is equivalent to". Nothing has *invalidated* the block in
//!      between: nobody gave it back, dropped `alloc`, or had a `&mut` to it. And no lifetime in
//!      the type of `alloc` can end before the box does, for that type is a part of the type of the
//!      box.
//!    - The alignment is the one that was asked for, and the size is not less than the one that was
//!      asked for, and not more than the one that was given. What was asked for is
//!      `Layout::new::<MaybeUninit<T>>()`, which is the layout of the pointee itself.
//!
//!    So the box gives the block back once, to the allocator that it came from, with the layout
//!    that it was asked for. A box of a `MaybeUninit<T>` that becomes one of a `T` keeps that
//!    layout.
//! 3. *"the pointee is a valid instance"*. Every byte pattern is a `MaybeUninit<T>`, an
//!    uninitialised one too. Nobody reads a `T` from it before one was written, through the safe
//!    `Box::write`.
//!
//! **Where a `T` has no size,** a box "may use any sufficiently aligned non-null pointer", which
//! `NonNull::dangling` is. Its destructor gives nothing back then, and nothing was asked for.
//!
//! **Nobody else has the pointer.** The blocks of an allocator are "wholly disjoint", it "must not
//! touch" one that is allocated, and here the pointer goes from `allocate` into the box and nowhere
//! else.
//!
//! **Nothing between the two can fail.** `allocate` may not unwind, and a cast does not. So where
//! there is a block there is a box that owns it, and no block is lost.
//!
//! Beside std this rests on what every impl of `Allocator` promises, and that is an `unsafe` trait.
//! It asks nothing of the clone of an allocator, and nothing of any safe trait.

use core::{
  alloc::{AllocError, Allocator, Layout},
  mem::MaybeUninit,
  ptr::NonNull,
};
use std::boxed::Box;

/// Puts `value` into a box of `alloc`.
///
/// # Errors
///
/// [`AllocError`] when `alloc` gives no memory. The value is dropped then.
#[inline]
pub(crate) fn boxed<T, A: Allocator>(value: T, alloc: A) -> Result<Box<T, A>, AllocError> {
  Ok(Box::write(room(alloc)?, value))
}

/// The room of one `T`, from `alloc`.
#[allow(
  unsafe_code,
  reason = "std's function that can say no, `Box::try_new_uninit_in`, is not stable"
)]
#[inline]
fn room<T, A: Allocator>(alloc: A) -> Result<Box<MaybeUninit<T>, A>, AllocError> {
  let layout = Layout::new::<MaybeUninit<T>>();
  let block: NonNull<MaybeUninit<T>> = if layout.size() == 0 {
    NonNull::dangling()
  } else {
    alloc.allocate(layout)?.cast()
  };
  // SAFETY: `block` is a block of `alloc` for exactly this layout, and nobody else has it. Or a `T`
  // has no size, and `block` is aligned and not null. A `MaybeUninit` may hold anything. The docs
  // of this file go through what a box asks for.
  Ok(unsafe { Box::from_raw_in(block.as_ptr(), alloc) })
}

/// Puts `value` into the `room` that a `T` has left. It stands there where the two types are laid
/// out alike, and otherwise in room from the same allocator, for which the old one is given back
/// first.
///
/// So a value is taken out of its box with `Box::take`, made into another one by whatever can fail,
/// and put back here. If something fails on the way, the room is dropped, and with it given back.
///
/// # Errors
///
/// [`AllocError`] when the allocator gives no memory. The value is dropped then.
#[inline]
pub(crate) fn refilled<T, U, A: Allocator + Clone>(
  room: Box<MaybeUninit<T>, A>,
  value: U,
) -> Result<Box<U, A>, AllocError> {
  if Layout::new::<T>() == Layout::new::<U>() {
    // `Box::map` keeps the memory where the layouts are equal, and asks for some otherwise.
    let room = Box::map(room, |_| MaybeUninit::uninit());
    return Ok(Box::write(room, value));
  }
  let alloc = Box::allocator(&room).clone();
  drop(room);
  boxed(value, alloc)
}

#[cfg(test)]
mod tests;
