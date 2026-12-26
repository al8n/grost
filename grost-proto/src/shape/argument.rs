//! What generic code asks of a type parameter `T` that it reads as `T` and as `T!`, the same type
//! without its null.
//!
//! [`Nullness`] says which type `T!` is, and cannot say what the two have in common. Each trait here
//! only names a set of bounds, and every type that meets them has it. There are five, because a borrow
//! has the first and the fourth, and not the others.
//!
//! `S` is the scope of a schema, a type of the crate that holds it.

use vitrina::Nullness;

use super::{Complete, Encodable, Never, OwnedShape, Selectable, Shape};
use crate::{alloc::Global, flavor::Flavor};

/// A type argument: `T!` differs from `T` in its null alone, so the two have one selector.
pub trait Arg<S>:
  Selectable
  + Nullness<S, NonNull: Selectable<Selector = <Self as Selectable>::Selector, Null = Never>>
{
}

impl<S, T> Arg<S> for T
where
  T: Selectable + Nullness<S>,
  <T as Nullness<S>>::NonNull: Selectable<Selector = <T as Selectable>::Selector, Null = Never>,
{
}

/// A type argument that owns what it holds. `T!` has the same partial value.
pub trait OwnedArg<S>:
  Arg<S>
  + OwnedShape
  + Nullness<S, NonNull: OwnedShape<PartialValue = <Self as OwnedShape>::PartialValue>>
{
}

impl<S, T> OwnedArg<S> for T
where
  T: Arg<S> + OwnedShape + Nullness<S>,
  <T as Nullness<S>>::NonNull: OwnedShape<PartialValue = <T as OwnedShape>::PartialValue>,
{
}

/// A type argument that owns what it holds, and goes to a part and back over `A`. So does `T!`.
pub trait CompleteArg<S, A = Global>:
  OwnedArg<S> + Complete<A> + Nullness<S, NonNull: Complete<A>>
{
}

impl<S, A, T> CompleteArg<S, A> for T
where
  T: OwnedArg<S> + Complete<A> + Nullness<S>,
  <T as Nullness<S>>::NonNull: Complete<A>,
{
}

/// A type argument that the flavor `F` can write. `T!` has no null, so its
/// [`Single`](Encodable::Single) is the [`Value`](Encodable::Value) of `T`.
pub trait EncodeParam<S, F: Flavor>:
  Arg<S>
  + Encodable<F>
  + Nullness<
    S,
    NonNull: Encodable<
      F,
      Value = <Self as Encodable<F>>::Value,
      Single = <Self as Encodable<F>>::Value,
    >,
  >
{
}

impl<S, F, T> EncodeParam<S, F> for T
where
  F: Flavor,
  T: Arg<S> + Encodable<F> + Nullness<S>,
  <T as Nullness<S>>::NonNull:
    Encodable<F, Value = <T as Encodable<F>>::Value, Single = <T as Encodable<F>>::Value>,
{
}

/// A type argument that has every shape under the flavor `F`.
pub trait Param<S, F: Flavor, A = Global>:
  CompleteArg<S, A> + EncodeParam<S, F> + Shape<F, A> + Nullness<S, NonNull: Shape<F, A>>
{
}

impl<S, F, A, T> Param<S, F, A> for T
where
  F: Flavor,
  T: CompleteArg<S, A> + EncodeParam<S, F> + Shape<F, A> + Nullness<S>,
  <T as Nullness<S>>::NonNull: Shape<F, A>,
{
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
