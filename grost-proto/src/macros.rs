/// Writes the ways between a whole message and a part of it: `TryFrom` both ways, `into_partial()` for
/// the whole, `complete()` for the part, and the part's `Default`, which is nothing of the message.
///
/// ```ignore
/// grost_proto::message_parts! {
///   [] User, PartialUser { id, name, nick, admin }
/// }
/// ```
///
/// `[T: CompleteArg<Scope>]` stands there for a message with a type parameter.
///
/// For a message read under any allocator, a second line adds `into_partial_in` and `complete_in`
/// while keeping `Default`, `TryFrom`, `into_partial()` and `complete()` on the default allocator
/// alone.
///
/// The derive calls it, and the two are released in one step. So it can change in any release.
#[doc(hidden)]
#[macro_export]
macro_rules! message_parts {
  ([$($generics:tt)*] $whole:ty, $part:ty { $($field:ident),* $(,)? }) => {
    impl<$($generics)*> ::core::convert::TryFrom<$whole> for $part {
      type Error = $crate::error::CompleteError;

      #[inline]
      fn try_from(whole: $whole) -> ::core::result::Result<Self, Self::Error> {
        $crate::narrow::into_part(whole)
      }
    }

    impl<$($generics)*> ::core::convert::TryFrom<$part> for $whole {
      type Error = $crate::error::CompleteError;

      #[inline]
      fn try_from(part: $part) -> ::core::result::Result<Self, Self::Error> {
        part.complete()
      }
    }

    /// Nothing of the message.
    impl<$($generics)*> ::core::default::Default for $part {
      #[inline]
      fn default() -> Self {
        Self { $($field: ::core::default::Default::default(),)* }
      }
    }

    impl<$($generics)*> $whole {
      /// A part that has all of this message.
      ///
      /// It has no limit: the message is there already. With one, call `Complete::into_partial` on the
      /// whole type.
      ///
      /// # Errors
      ///
      /// As for that function.
      #[inline]
      pub fn into_partial(self) -> ::core::result::Result<$part, $crate::error::CompleteError> {
        $crate::narrow::into_part(self)
      }
    }

    impl<$($generics)*> $part {
      /// The whole message, where no field is missing that may not be null.
      ///
      /// What it takes more than this part is held to the default limits, once for all that stands in
      /// it. With limits of your own, or with one budget for many values, call `Complete::complete` on
      /// the whole type.
      ///
      /// # Errors
      ///
      /// As for that function.
      pub fn complete(self) -> ::core::result::Result<$whole, $crate::error::CompleteError> {
        <$whole as $crate::shape::Complete>::complete(
          self,
          &mut ::core::default::Default::default(),
        )
      }
    }
  };
  (
    [$($def_generics:tt)*] $def_whole:ty, $def_part:ty;
    [$($in_generics:tt)*] in $alloc:ty: $in_whole:ty, $in_part:ty
    $(where [$($where_in:tt)*])?
    { $($field:ident),* $(,)? }
  ) => {
    $crate::message_parts! {
      [$($def_generics)*] $def_whole, $def_part { $($field),* }
    }
    $crate::message_parts! {
      @in [$($in_generics)*] in $alloc: $in_whole, $in_part $(where [$($where_in)*])?
    }
  };
  (
    [$($def_generics:tt)*] in $default:ty: $def_whole:ty, $def_part:ty;
    [$($in_generics:tt)*] in $alloc:ty: $in_whole:ty, $in_part:ty
    $(where [$($where_in:tt)*])?
    { $($field:ident),* $(,)? }
  ) => {
    impl<$($def_generics)*> ::core::convert::TryFrom<$def_whole> for $def_part
    where
      for<'x> $default: $crate::alloc::DefaultIn<'x>,
    {
      type Error = $crate::error::CompleteError;

      #[inline]
      fn try_from(whole: $def_whole) -> ::core::result::Result<Self, Self::Error> {
        $crate::narrow::into_part_in(whole, <$default as ::core::default::Default>::default())
      }
    }

    impl<$($def_generics)*> ::core::convert::TryFrom<$def_part> for $def_whole
    where
      for<'x> $default: $crate::alloc::DefaultIn<'x>,
    {
      type Error = $crate::error::CompleteError;

      #[inline]
      fn try_from(part: $def_part) -> ::core::result::Result<Self, Self::Error> {
        part.complete()
      }
    }

    /// Nothing of the message.
    impl<$($def_generics)*> ::core::default::Default for $def_part {
      #[inline]
      fn default() -> Self {
        Self { $($field: ::core::default::Default::default(),)* }
      }
    }

    impl<$($def_generics)*> $def_whole
    where
      for<'x> $default: $crate::alloc::DefaultIn<'x>,
    {
      /// A part that has all of this message.
      ///
      /// It has no limit: the message is there already. With one, call `Complete::into_partial` on the
      /// whole type.
      ///
      /// # Errors
      ///
      /// As for that function.
      #[inline]
      pub fn into_partial(
        self,
      ) -> ::core::result::Result<$def_part, $crate::error::CompleteError> {
        $crate::narrow::into_part_in(self, <$default as ::core::default::Default>::default())
      }
    }

    impl<$($def_generics)*> $def_part
    where
      for<'x> $default: $crate::alloc::DefaultIn<'x>,
    {
      /// The whole message, where no field is missing that may not be null.
      ///
      /// What it takes more than this part is held to the default limits, once for all that stands in
      /// it. With limits of your own, or with one budget for many values, call `Complete::complete` on
      /// the whole type.
      ///
      /// # Errors
      ///
      /// As for that function.
      pub fn complete(self) -> ::core::result::Result<$def_whole, $crate::error::CompleteError> {
        $crate::narrow::complete_part_in(self, <$default as ::core::default::Default>::default())
      }
    }

    $crate::message_parts! {
      @in [$($in_generics)*] in $alloc: $in_whole, $in_part $(where [$($where_in)*])?
    }
  };
  (
    [$($def_generics:tt)*] $whole:ty, $part:ty;
    for [$($reader:tt)*] in $alloc:ty $(where [$($where_in:tt)*])?
    { $($field:ident),* $(,)? }
  ) => {
    $crate::message_parts! {
      [$($def_generics)*] $whole, $part { $($field),* }
    }

    impl<$($def_generics)*> $whole {
      /// A part that has all of this message, using `alloc` as the budget's allocator.
      ///
      /// # Errors
      ///
      /// Those of `Complete::into_partial`.
      #[inline]
      pub fn into_partial_in<$($reader)*>(
        self,
        alloc: $alloc,
      ) -> ::core::result::Result<$part, $crate::error::CompleteError>
      $(where $($where_in)*)?
      {
        $crate::narrow::into_part_in(self, alloc)
      }
    }

    impl<$($def_generics)*> $part {
      /// The whole message, completed under the default limits with `alloc`.
      ///
      /// # Errors
      ///
      /// Those of `Complete::complete`.
      pub fn complete_in<$($reader)*>(
        self,
        alloc: $alloc,
      ) -> ::core::result::Result<$whole, $crate::error::CompleteError>
      $(where $($where_in)*)?
      {
        $crate::narrow::complete_part_in(self, alloc)
      }
    }
  };
  (
    @in [$($in_generics:tt)*] in $alloc:ty: $in_whole:ty, $in_part:ty
    $(where [$($where_in:tt)*])?
  ) => {
    impl<$($in_generics)*> $in_whole $(where $($where_in)*)? {
      /// A part that has all of this message, using `alloc` as the budget's allocator.
      ///
      /// # Errors
      ///
      /// Those of `Complete::into_partial`.
      #[inline]
      pub fn into_partial_in(
        self,
        alloc: $alloc,
      ) -> ::core::result::Result<$in_part, $crate::error::CompleteError> {
        $crate::narrow::into_part_in(self, alloc)
      }
    }

    impl<$($in_generics)*> $in_part $(where $($where_in)*)? {
      /// The whole message, completed under the default limits with `alloc`.
      ///
      /// # Errors
      ///
      /// Those of `Complete::complete`.
      pub fn complete_in(
        self,
        alloc: $alloc,
      ) -> ::core::result::Result<$in_whole, $crate::error::CompleteError> {
        $crate::narrow::complete_part_in(self, alloc)
      }
    }
  };
}

/// Writes what everybody can do with a borrowed shape: an accessor for each field, `Debug` and `Clone`.
///
/// ```ignore
/// grost_proto::borrowed_shape! {
///   ['a] CommentRef<'a> as "CommentRef" {
///     /// What it says.
///     text -> &'a str = copy,
///     /// The answers to it.
///     replies -> &[CommentRef<'a>] = lend,
///     /// The comment that it quotes.
///     quoted -> Option<&CommentRef<'a>> = as_deref,
///   }
/// }
/// ```
///
/// Behind the type that an accessor gives stands how the field is lent: `copy`, `lend`, `as_ref` or
/// `as_deref`. A derive would ask for `T: Debug` where the shape has a type parameter, though whatever
/// borrows has it, and would print `__meta`.
///
/// The derive calls it, and the two are released in one step. So it can change in any release.
#[doc(hidden)]
#[macro_export]
macro_rules! borrowed_shape {
  (
    [$($generics:tt)*] $shape:ty as $name:literal $(where [$($where:tt)*])? {
      $($(#[$doc:meta])* $field:ident -> $lent:ty = $how:ident,)*
    }
  ) => {
    // Whether an impl names the lifetime a second time depends on the fields.
    #[allow(single_use_lifetimes)]
    impl<$($generics)*> $shape $(where $($where)*)? {
      $(
        $(#[$doc])*
        #[inline]
        pub fn $field(&self) -> $lent {
          $crate::borrowed_shape!(@$how self $field)
        }
      )*
    }

    #[allow(single_use_lifetimes)]
    impl<$($generics)*> ::core::fmt::Debug for $shape $(where $($where)*)? {
      fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.debug_struct($name)
          $(.field(::core::stringify!($field), &self.$field))*
          .finish()
      }
    }

    #[allow(single_use_lifetimes)]
    impl<$($generics)*> ::core::clone::Clone for $shape $(where $($where)*)? {
      fn clone(&self) -> Self {
        Self {
          $($field: ::core::clone::Clone::clone(&self.$field),)*
          __meta: ::core::clone::Clone::clone(&self.__meta),
        }
      }
    }
  };
  (@copy $this:ident $field:ident) => {
    $this.$field
  };
  (@lend $this:ident $field:ident) => {
    &$this.$field
  };
  (@as_ref $this:ident $field:ident) => {
    $this.$field.as_ref()
  };
  (@as_deref $this:ident $field:ident) => {
    $this.$field.as_deref()
  };
}
