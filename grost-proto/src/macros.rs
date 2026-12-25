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
        Self { $($field: ::core::option::Option::None,)* }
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
    [$($generics:tt)*] $shape:ty as $name:literal {
      $($(#[$doc:meta])* $field:ident -> $lent:ty = $how:ident,)*
    }
  ) => {
    // Whether an impl names the lifetime a second time depends on the fields.
    #[allow(single_use_lifetimes)]
    impl<$($generics)*> $shape {
      $(
        $(#[$doc])*
        #[inline]
        pub fn $field(&self) -> $lent {
          $crate::borrowed_shape!(@$how self $field)
        }
      )*
    }

    #[allow(single_use_lifetimes)]
    impl<$($generics)*> ::core::fmt::Debug for $shape {
      fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.debug_struct($name)
          $(.field(::core::stringify!($field), &self.$field))*
          .finish()
      }
    }

    #[allow(single_use_lifetimes)]
    impl<$($generics)*> ::core::clone::Clone for $shape {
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
