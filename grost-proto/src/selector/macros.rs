/// Writes the index and the selector of a message.
///
/// ```ignore
/// grost_proto::message_selector! {
///   /// What is wanted of a [`User`].
///   pub UserSelector [] UserIndex 1 {
///     id want_id set_id: <u32 as Selectable>::Selector = Id 0,
///     address want_address set_address: <Address as Selectable>::Selector = Address 4,
///   }
/// }
/// ```
///
/// - `[S]` stands there for a message with a type parameter, and `S` is the selector of that. `[S, R]`
///   is for two. Give it each parameter, also one that no line names. Without `; A`, a generic
///   selector reads under `Global` alone, even when every type argument is `()`. An allocator-generic
///   message takes all of its memory from its allocator, so any generic field message it holds must
///   carry `; A` as well.
/// - `[; A]` or `[S; A]` adds an allocator parameter `A: Allocator + Clone = Global` for the boxes of
///   nested parts. Each field line then names both `set_*` (over `Global`) and `set_*_in` (over `A`).
///   Leave `; A` out when no field holds a boxed part. Every concrete field selector in a `[; A]` or
///   `[S; A]` message must take `A` or hold no `Global`-only boxes (a leaf, an `inside` selector, or
///   a non-generic selector whose fields hold none); a `Global`-only selector (including an
///   allocator-free `[S]` selector) cannot stand inside an allocator-generic selector.
/// - `inside` in front of the visibility holds this selector in place inside its holder
///   ([`InPlace`](crate::selector::InPlace)) rather than behind a pointer
///   ([`Part`](crate::selector::Part)). It takes `[]` alone (no type parameters and no allocator
///   parameter): only a concrete message that owns no memory may say so, and a message with a type
///   parameter goes the ordinary way.
/// - The number behind the index is that of the bytes in the set of places: `n / 8 + 1` for `n`
///   places, the reserved ones counted.
/// - Each line has the name of a field, those of its methods, the selector of its type, and its
///   variant and its place. The places ascend, because the bytes of a selector follow them. In
///   another order this does not compile.
///
/// Nobody has to say which field is a leaf.
///
/// The word `tagged` in front of the visibility (or `inside`) says that the message has declared its
/// tags, and writes what is needed to send and receive the selector. Leave it out for a message whose
/// tags nobody declared: a place is only a position in the source there, so nobody may send it. The
/// word names no flavor, because the bytes of a selector are the same under each.
///
/// The derive calls it, and the two are released in one step. So it can change in any release.
#[doc(hidden)]
#[macro_export]
macro_rules! message_selector {
  (
    $(#[$meta:meta])*
    tagged inside $vis:vis $name:ident [] $index:ident $bytes:literal { $($fields:tt)* }
  ) => {
    $crate::message_selector! {
      @no_alloc $(#[$meta])* inside $vis $name [] $index $bytes { $($fields)* }
    }
    $crate::message_selector! {
      @wire_no_alloc $name [] $index $bytes { $($fields)* }
    }
  };
  (
    $(#[$meta:meta])*
    tagged $vis:vis $name:ident [$($s:ident),* $(,)?; $a:ident] $index:ident $bytes:literal { $($fields:tt)* }
  ) => {
    $crate::message_selector! {
      @with_alloc $(#[$meta])* behind $vis $name [$($s),*; $a] $index $bytes { $($fields)* }
    }
    $crate::message_selector! {
      @wire_with_alloc $name [$($s),*; $a] $index $bytes { $($fields)* }
    }
  };
  (
    $(#[$meta:meta])*
    tagged $vis:vis $name:ident [$($s:ident),* $(,)?] $index:ident $bytes:literal { $($fields:tt)* }
  ) => {
    $crate::message_selector! {
      @no_alloc $(#[$meta])* behind $vis $name [$($s),*] $index $bytes { $($fields)* }
    }
    $crate::message_selector! {
      @wire_no_alloc $name [$($s),*] $index $bytes { $($fields)* }
    }
  };
  (
    $(#[$meta:meta])*
    inside $vis:vis $name:ident [] $index:ident $bytes:literal { $($fields:tt)* }
  ) => {
    $crate::message_selector! {
      @no_alloc $(#[$meta])* inside $vis $name [] $index $bytes { $($fields)* }
    }
  };
  (
    $(#[$meta:meta])*
    $vis:vis $name:ident [$($s:ident),* $(,)?; $a:ident] $index:ident $bytes:literal { $($fields:tt)* }
  ) => {
    $crate::message_selector! {
      @with_alloc $(#[$meta])* behind $vis $name [$($s),*; $a] $index $bytes { $($fields)* }
    }
  };
  (
    $(#[$meta:meta])*
    $vis:vis $name:ident [$($s:ident),* $(,)?] $index:ident $bytes:literal { $($fields:tt)* }
  ) => {
    $crate::message_selector! {
      @no_alloc $(#[$meta])* behind $vis $name [$($s),*] $index $bytes { $($fields)* }
    }
  };
  (@held behind) => {
    type Held<__HeldAlloc: $crate::alloc::Allocator + ::core::clone::Clone> =
      $crate::selector::Part<Self, __HeldAlloc>;
  };
  (@held inside) => {
    type Held<__HeldAlloc: $crate::alloc::Allocator + ::core::clone::Clone> =
      $crate::selector::InPlace<Self>;
  };
  (
    @index $vis:vis $name:ident $index:ident $bytes:literal {
      $($field:ident $variant:ident $place:literal),*
    }
  ) => {
    #[doc = ::core::concat!("A field that a [`", ::core::stringify!($name), "`] can name, by its place.")]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    $vis enum $index {
      $(
        #[doc = ::core::concat!("The field `", ::core::stringify!($field), "`.")]
        $variant = $place,
      )*
    }

    // A message can be private, and then nobody else can use what it does not.
    #[allow(dead_code)]
    impl $index {
      /// Its place: the rank of its tag among all the tags of the message, from 0.
      #[inline]
      pub const fn place(self) -> ::core::primitive::u32 {
        match self {
          $(Self::$variant => $place,)*
        }
      }

      /// The field at this place.
      #[inline]
      pub const fn at(place: ::core::primitive::u32) -> ::core::option::Option<Self> {
        match place {
          $($place => ::core::option::Option::Some(Self::$variant),)*
          _ => ::core::option::Option::None,
        }
      }
    }

    impl ::core::convert::From<$index> for ::core::primitive::u32 {
      #[inline]
      fn from(field: $index) -> Self {
        field.place()
      }
    }

    impl $crate::selector::Place for $index {
      const PLACES: ::core::primitive::u32 = $crate::selector::behind_the_last(&[$($place),*]);
    }

    const _: () = $crate::selector::check_places(&[$($place),*], $bytes);
  };
  (
    @wire_no_alloc $name:ident [$($s:ident),*] $index:ident $bytes:literal {
      $($field:ident $want:ident $set:ident: $part:ty = $variant:ident $place:literal),* $(,)?
    }
  ) => {
    impl<$($s: $crate::groto::selector::WireSelector),*> $crate::groto::selector::WireSelector
      for $name<$($s),*>
    {
      #[inline]
      fn encoded_len(&self) -> ::core::primitive::usize {
        $crate::groto::selector::message_len::<$bytes, Self>(self)
      }

      #[inline]
      fn write(
        &self,
        out: &mut $crate::groto::Out<'_>,
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        $crate::groto::selector::write_message::<$bytes, Self>(self, out)
      }

      #[inline]
      fn says_nothing(&self) -> ::core::primitive::bool {
        $crate::groto::selector::message_says_nothing::<$bytes, Self>(self)
      }
    }

    impl<$($s: $crate::groto::selector::WireSelector),*> $crate::groto::selector::Fields<$bytes>
      for $name<$($s),*>
    {
      #[inline]
      fn places(&self) -> impl ::core::iter::Iterator<Item = ::core::primitive::u32> {
        self.__places.iter()
      }

      fn each<__V: $crate::groto::selector::Visit>(
        &self,
        visit: &mut __V,
      ) -> ::core::result::Result<(), __V::Stop> {
        $(visit.field(self.$want())?;)*
        let _ = visit;
        ::core::result::Result::Ok(())
      }
    }

    $crate::message_selector! {
      @wire_read_no_alloc $name [$($s),*] $index $bytes {
        $($field $want $set: $part = $variant $place),*
      }
    }
  };
  (
    @wire_read_no_alloc $name:ident [] $index:ident $bytes:literal {
      $($field:ident $want:ident $set:ident: $part:ty = $variant:ident $place:literal),* $(,)?
    }
  ) => {
    impl<__HeldAlloc: $crate::alloc::Allocator + ::core::clone::Clone>
      $crate::groto::selector::ReadSelector<__HeldAlloc> for $name
    where
      $(
        <$part as $crate::selector::Selector>::Held<$crate::alloc::Global>:
          $crate::selector::Hold<$part, __HeldAlloc>,
        __HeldAlloc: $crate::groto::selector::SameAlloc<
          <<$part as $crate::selector::Selector>::Held<$crate::alloc::Global>
            as $crate::selector::ReadAlloc>::Target<__HeldAlloc>,
        >,
      )*
    {
      #[inline]
      fn read(
        &mut self,
        r: &mut $crate::groto::Reader<'_>,
        unknown: &mut $crate::groto::selector::UnknownPart<__HeldAlloc>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, __HeldAlloc>,
      ) -> ::core::result::Result<(), $crate::error::DecodeError> {
        $crate::groto::selector::read_message::<$bytes, Self, __HeldAlloc>(self, r, unknown, cx)
      }
    }

    impl<__HeldAlloc: $crate::alloc::Allocator + ::core::clone::Clone>
      $crate::groto::selector::ReadFields<$bytes, __HeldAlloc> for $name
    where
      $(
        <$part as $crate::selector::Selector>::Held<$crate::alloc::Global>:
          $crate::selector::Hold<$part, __HeldAlloc>,
        __HeldAlloc: $crate::groto::selector::SameAlloc<
          <<$part as $crate::selector::Selector>::Held<$crate::alloc::Global>
            as $crate::selector::ReadAlloc>::Target<__HeldAlloc>,
        >,
      )*
    {
      #[inline]
      fn knows(place: ::core::primitive::u32) -> ::core::primitive::bool {
        let _ = place;
        false $(|| place == $place)*
      }

      fn clear(&mut self) {
        self.__places = $crate::selector::Places::NONE;
        $(self.$field = <<$part as $crate::selector::Selector>::Held<$crate::alloc::Global>
          as $crate::selector::Held<$part>>::WHOLE;)*
      }

      fn insert_place(&mut self, place: ::core::primitive::u32) -> ::core::primitive::bool {
        $(if place == $place {
          self.insert($index::$variant);
          return true;
        })*
        let _ = place;
        false
      }

      // The part is read where it stays. One in which nothing is known is held as it is, and the field
      // stays wanted.
      fn read_part(
        &mut self,
        place: ::core::primitive::u32,
        r: &mut $crate::groto::Reader<'_>,
        unknown: &mut $crate::groto::selector::UnknownPart<__HeldAlloc>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, __HeldAlloc>,
      ) -> ::core::result::Result<::core::primitive::bool, $crate::error::DecodeError> {
        $(if place == $place {
          <__HeldAlloc as $crate::groto::selector::SameAlloc<
            <<$part as $crate::selector::Selector>::Held<$crate::alloc::Global>
              as $crate::selector::ReadAlloc>::Target<__HeldAlloc>,
          >>::read_held::<$part, _>(&mut self.$field, r, unknown, cx)?;
          self.__places = self.__places.with($place);
          return ::core::result::Result::Ok(true);
        })*
        let _ = (place, r, unknown, cx);
        ::core::result::Result::Ok(false)
      }
    }
  };
  (
    @wire_read_no_alloc $name:ident [$($s:ident),+] $index:ident $bytes:literal {
      $($field:ident $want:ident $set:ident: $part:ty = $variant:ident $place:literal),* $(,)?
    }
  ) => {
    impl<$($s: $crate::groto::selector::ReadSelector<$crate::alloc::Global>),+>
      $crate::groto::selector::ReadSelector<$crate::alloc::Global> for $name<$($s),+>
    {
      #[inline]
      fn read(
        &mut self,
        r: &mut $crate::groto::Reader<'_>,
        unknown: &mut $crate::groto::selector::UnknownPart<$crate::alloc::Global>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, $crate::alloc::Global>,
      ) -> ::core::result::Result<(), $crate::error::DecodeError> {
        $crate::groto::selector::read_message::<$bytes, Self, $crate::alloc::Global>(
          self, r, unknown, cx,
        )
      }
    }

    impl<$($s: $crate::groto::selector::ReadSelector<$crate::alloc::Global>),+>
      $crate::groto::selector::ReadFields<$bytes, $crate::alloc::Global> for $name<$($s),+>
    {
      #[inline]
      fn knows(place: ::core::primitive::u32) -> ::core::primitive::bool {
        let _ = place;
        false $(|| place == $place)*
      }

      fn clear(&mut self) {
        self.__places = $crate::selector::Places::NONE;
        $(self.$field = <<$part as $crate::selector::Selector>::Held<$crate::alloc::Global>
          as $crate::selector::Held<$part>>::WHOLE;)*
      }

      fn insert_place(&mut self, place: ::core::primitive::u32) -> ::core::primitive::bool {
        $(if place == $place {
          self.insert($index::$variant);
          return true;
        })*
        let _ = place;
        false
      }

      // The part is read where it stays. One in which nothing is known is held as it is, and the field
      // stays wanted.
      fn read_part(
        &mut self,
        place: ::core::primitive::u32,
        r: &mut $crate::groto::Reader<'_>,
        unknown: &mut $crate::groto::selector::UnknownPart<$crate::alloc::Global>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, $crate::alloc::Global>,
      ) -> ::core::result::Result<::core::primitive::bool, $crate::error::DecodeError> {
        $(if place == $place {
          <$part as $crate::groto::selector::ReadSelector<$crate::alloc::Global>>::read_own(
            &mut self.$field,
            r,
            unknown,
            cx,
          )?;
          self.__places = self.__places.with($place);
          return ::core::result::Result::Ok(true);
        })*
        let _ = (place, r, unknown, cx);
        ::core::result::Result::Ok(false)
      }
    }
  };
  (
    @wire_with_alloc $name:ident [$($s:ident),*; $a:ident] $index:ident $bytes:literal {
      $($field:ident $want:ident $set:ident $set_in:ident: $part:ty = $variant:ident $place:literal),* $(,)?
    }
  ) => {
    impl<
      $($s: $crate::groto::selector::WireSelector,)*
      $a: $crate::alloc::Allocator + ::core::clone::Clone,
    > $crate::groto::selector::WireSelector for $name<$($s,)* $a> {
      #[inline]
      fn encoded_len(&self) -> ::core::primitive::usize {
        $crate::groto::selector::message_len::<$bytes, Self>(self)
      }

      #[inline]
      fn write(
        &self,
        out: &mut $crate::groto::Out<'_>,
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        $crate::groto::selector::write_message::<$bytes, Self>(self, out)
      }

      #[inline]
      fn says_nothing(&self) -> ::core::primitive::bool {
        $crate::groto::selector::message_says_nothing::<$bytes, Self>(self)
      }
    }

    impl<
      $($s: $crate::groto::selector::WireSelector,)*
      $a: $crate::alloc::Allocator + ::core::clone::Clone,
    > $crate::groto::selector::Fields<$bytes> for $name<$($s,)* $a> {
      #[inline]
      fn places(&self) -> impl ::core::iter::Iterator<Item = ::core::primitive::u32> {
        self.__places.iter()
      }

      fn each<__V: $crate::groto::selector::Visit>(
        &self,
        visit: &mut __V,
      ) -> ::core::result::Result<(), __V::Stop> {
        $(visit.field(self.$want())?;)*
        let _ = visit;
        ::core::result::Result::Ok(())
      }
    }

    impl<
      $($s: $crate::groto::selector::ReadSelector<$a>,)*
      $a: $crate::alloc::Allocator + ::core::clone::Clone,
    > $crate::groto::selector::ReadSelector<$a> for $name<$($s,)* $a> {
      #[inline]
      fn read(
        &mut self,
        r: &mut $crate::groto::Reader<'_>,
        unknown: &mut $crate::groto::selector::UnknownPart<$a>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, $a>,
      ) -> ::core::result::Result<(), $crate::error::DecodeError> {
        $crate::groto::selector::read_message::<$bytes, Self, $a>(self, r, unknown, cx)
      }
    }

    impl<
      $($s: $crate::groto::selector::ReadSelector<$a>,)*
      $a: $crate::alloc::Allocator + ::core::clone::Clone,
    > $crate::groto::selector::ReadFields<$bytes, $a> for $name<$($s,)* $a> {
      #[inline]
      fn knows(place: ::core::primitive::u32) -> ::core::primitive::bool {
        let _ = place;
        false $(|| place == $place)*
      }

      fn clear(&mut self) {
        self.__places = $crate::selector::Places::NONE;
        $(self.$field = <<$part as $crate::selector::Selector>::Held<$a>
          as $crate::selector::Held<$part>>::WHOLE;)*
      }

      fn insert_place(&mut self, place: ::core::primitive::u32) -> ::core::primitive::bool {
        $(if place == $place {
          self.insert($index::$variant);
          return true;
        })*
        let _ = place;
        false
      }

      // The part is read where it stays. One in which nothing is known is held as it is, and the field
      // stays wanted.
      fn read_part(
        &mut self,
        place: ::core::primitive::u32,
        r: &mut $crate::groto::Reader<'_>,
        unknown: &mut $crate::groto::selector::UnknownPart<$a>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto, $a>,
      ) -> ::core::result::Result<::core::primitive::bool, $crate::error::DecodeError> {
        $(if place == $place {
          <$part as $crate::groto::selector::ReadSelector<$a>>::read_own(
            &mut self.$field,
            r,
            unknown,
            cx,
          )?;
          self.__places = self.__places.with($place);
          return ::core::result::Result::Ok(true);
        })*
        let _ = (place, r, unknown, cx);
        ::core::result::Result::Ok(false)
      }
    }
  };
  (
    @no_alloc $(#[$meta:meta])* $held:ident $vis:vis $name:ident [$($s:ident),*] $index:ident $bytes:literal {
      $($field:ident $want:ident $set:ident: $part:ty = $variant:ident $place:literal),* $(,)?
    }
  ) => {
    $crate::message_selector! {
      @index $vis $name $index $bytes { $($field $variant $place),* }
    }

    $(#[$meta])*
    // Beside a bit that is not set, and beside a field that is wanted whole, stands `WHOLE`. Every
    // road keeps it so, and so `PartialEq`, `Eq` and `Hash` are right.
    $vis struct $name<$($s: $crate::selector::Selector),*> {
      __places: $crate::selector::Places<$bytes>,
      $($field: <$part as $crate::selector::Selector>::Held<$crate::alloc::Global>,)*
      // A message has parameters that no field of its selector names.
      __of: ::core::marker::PhantomData<fn() -> ($($s,)*)>,
    }

    $crate::message_selector! {
      @traits $held $name [$($s),*] [$($s: $crate::selector::Selector),*] $bytes {
        $($field $want: $part = $place),*
      }
    }

    #[allow(dead_code)]
    impl<$($s: $crate::selector::Selector),*> $name<$($s),*> {
      /// Everything, what a later version of the message adds included.
      pub const ALL: Self = Self::__whole($crate::selector::Places::ALL);

      /// Nothing.
      pub const NONE: Self = Self::__whole($crate::selector::Places::NONE);

      const __KNOWN: $crate::selector::Places<$bytes> = $crate::selector::Places::of(&[$($place),*]);

      const fn __whole(places: $crate::selector::Places<$bytes>) -> Self {
        Self {
          __places: places,
          $($field: <<$part as $crate::selector::Selector>::Held<$crate::alloc::Global>
            as $crate::selector::Held<$part>>::WHOLE,)*
          __of: ::core::marker::PhantomData,
        }
      }

      /// Nothing.
      pub const fn none() -> Self {
        Self::__whole($crate::selector::Places::NONE)
      }

      /// These fields, each of them whole.
      pub const fn of(fields: &[$index]) -> Self {
        let (mut places, mut i) = ($crate::selector::Places::NONE, 0);
        while i < fields.len() {
          places = places.with(fields[i].place());
          i += 1;
        }
        Self::__whole(places)
      }

      /// Whether anything of the field is wanted.
      #[inline]
      pub const fn contains(&self, field: $index) -> ::core::primitive::bool {
        self.__places.has(field.place())
      }

      /// Adds the whole field.
      pub fn insert(&mut self, field: $index) {
        self.__places = self.__places.with(field.place());
        self.__widen(field)
      }

      /// Takes the whole field out. *Everything* without one field is each other field of this version,
      /// by its name.
      pub fn remove(&mut self, field: $index) {
        self.__places = self.__named().without(field.place());
        self.__widen(field)
      }

      /// The fields by their names, where everything is wanted.
      fn __named(&self) -> $crate::selector::Places<$bytes> {
        if self.__places.is_all() {
          Self::__KNOWN
        } else {
          self.__places
        }
      }

      /// Lets go of the part that stands beside the bit of the field.
      fn __widen(&mut self, field: $index) {
        match field {
          $($index::$variant => {
            self.$field = <<$part as $crate::selector::Selector>::Held<$crate::alloc::Global>
              as $crate::selector::Held<$part>>::WHOLE
          })*
        }
      }

      $(
        #[doc = ::core::concat!("What is wanted of `", ::core::stringify!($field), "`.")]
        #[inline]
        pub fn $want(&self) -> $crate::selector::Want<'_, $part> {
          $crate::selector::Want::of(self.__places.has($place), &self.$field)
        }

        #[doc = ::core::concat!(
          "Wants exactly `part` of `", ::core::stringify!($field), "`, and no more. A part that is \
           everything wants the whole field, and one that is nothing takes it out.\n\n# Errors\n\n\
           `AllocError` when the default allocator gives no memory, leaving this selector unchanged."
        )]
        pub fn $set(
          &mut self,
          part: $part,
        ) -> ::core::result::Result<(), $crate::alloc::AllocError> {
          if <$part as $crate::selector::Selector>::is_all(&part) {
            self.insert($index::$variant);
            ::core::result::Result::Ok(())
          } else if <$part as $crate::selector::Selector>::is_none(&part) {
            self.remove($index::$variant);
            ::core::result::Result::Ok(())
          } else {
            let held = <<$part as $crate::selector::Selector>::Held<$crate::alloc::Global>
              as $crate::selector::Hold<$part, $crate::alloc::Global>>::hold(
              part,
              $crate::alloc::global(),
            )?;
            self.__places = self.__named().with($place);
            self.$field = held;
            ::core::result::Result::Ok(())
          }
        }
      )*
    }
  };
  (
    @with_alloc $(#[$meta:meta])* $held:ident $vis:vis $name:ident [$($s:ident),*; $a:ident] $index:ident $bytes:literal {
      $($field:ident $want:ident $set:ident $set_in:ident: $part:ty = $variant:ident $place:literal),* $(,)?
    }
  ) => {
    $crate::message_selector! {
      @index $vis $name $index $bytes { $($field $variant $place),* }
    }

    $(#[$meta])*
    // Beside a bit that is not set, and beside a field that is wanted whole, stands `WHOLE`. Every
    // road keeps it so, and so `PartialEq`, `Eq` and `Hash` are right.
    $vis struct $name<
      $($s: $crate::selector::Selector,)*
      $a: $crate::alloc::Allocator + ::core::clone::Clone = $crate::alloc::Global,
    > {
      __places: $crate::selector::Places<$bytes>,
      $($field: <$part as $crate::selector::Selector>::Held<$a>,)*
      // A message has parameters that no field of its selector names.
      __of: ::core::marker::PhantomData<fn() -> ($($s,)* $a,)>,
    }

    $crate::message_selector! {
      @traits $held $name [$($s,)* $a] [
        $($s: $crate::selector::Selector,)*
        $a: $crate::alloc::Allocator + ::core::clone::Clone
      ] $bytes {
        $($field $want: $part = $place),*
      }
    }

    #[allow(dead_code)]
    impl<
      $($s: $crate::selector::Selector,)*
      $a: $crate::alloc::Allocator + ::core::clone::Clone,
    > $name<$($s,)* $a> {
      const __KNOWN: $crate::selector::Places<$bytes> = $crate::selector::Places::of(&[$($place),*]);

      const fn __whole(places: $crate::selector::Places<$bytes>) -> Self {
        Self {
          __places: places,
          $($field: <<$part as $crate::selector::Selector>::Held<$a>
            as $crate::selector::Held<$part>>::WHOLE,)*
          __of: ::core::marker::PhantomData,
        }
      }

      /// Nothing.
      pub const fn none() -> Self {
        Self::__whole($crate::selector::Places::NONE)
      }

      /// Whether anything of the field is wanted.
      #[inline]
      pub const fn contains(&self, field: $index) -> ::core::primitive::bool {
        self.__places.has(field.place())
      }

      /// Adds the whole field.
      pub fn insert(&mut self, field: $index) {
        self.__places = self.__places.with(field.place());
        self.__widen(field)
      }

      /// Takes the whole field out. *Everything* without one field is each other field of this version,
      /// by its name.
      pub fn remove(&mut self, field: $index) {
        self.__places = self.__named().without(field.place());
        self.__widen(field)
      }

      /// The fields by their names, where everything is wanted.
      fn __named(&self) -> $crate::selector::Places<$bytes> {
        if self.__places.is_all() {
          Self::__KNOWN
        } else {
          self.__places
        }
      }

      /// Lets go of the part that stands beside the bit of the field.
      fn __widen(&mut self, field: $index) {
        match field {
          $($index::$variant => {
            self.$field = <<$part as $crate::selector::Selector>::Held<$a>
              as $crate::selector::Held<$part>>::WHOLE
          })*
        }
      }

      $(
        #[doc = ::core::concat!("What is wanted of `", ::core::stringify!($field), "`.")]
        #[inline]
        pub fn $want(&self) -> $crate::selector::Want<'_, $part> {
          $crate::selector::Want::of(self.__places.has($place), &self.$field)
        }

        #[doc = ::core::concat!(
          "Wants exactly `part` of `", ::core::stringify!($field), "`, and no more, taking memory \
           from `alloc` where it needs any. A part that is everything wants the whole field, and \
           one that is nothing takes it out.\n\n# Errors\n\n`AllocError` when `alloc` gives no \
           memory, leaving this selector unchanged."
        )]
        pub fn $set_in(
          &mut self,
          part: $part,
          alloc: $a,
        ) -> ::core::result::Result<(), $crate::alloc::AllocError> {
          if <$part as $crate::selector::Selector>::is_all(&part) {
            self.insert($index::$variant);
            ::core::result::Result::Ok(())
          } else if <$part as $crate::selector::Selector>::is_none(&part) {
            self.remove($index::$variant);
            ::core::result::Result::Ok(())
          } else {
            let held = <<$part as $crate::selector::Selector>::Held<$a>
              as $crate::selector::Hold<$part, $a>>::hold(part, alloc)?;
            self.__places = self.__named().with($place);
            self.$field = held;
            ::core::result::Result::Ok(())
          }
        }
      )*
    }

    const _: () = {
      #[allow(dead_code)]
      type $a = $crate::alloc::Global;

      #[allow(dead_code)]
      impl<$($s: $crate::selector::Selector),*> $name<$($s,)* $a> {
        /// Everything, what a later version of the message adds included.
        pub const ALL: Self = Self::__whole($crate::selector::Places::ALL);

        /// Nothing.
        pub const NONE: Self = Self::__whole($crate::selector::Places::NONE);

        /// These fields, each of them whole.
        pub const fn of(fields: &[$index]) -> Self {
          let (mut places, mut i) = ($crate::selector::Places::NONE, 0);
          while i < fields.len() {
            places = places.with(fields[i].place());
            i += 1;
          }
          Self::__whole(places)
        }

        $(
          #[doc = ::core::concat!(
            "Wants exactly `part` of `", ::core::stringify!($field), "`, and no more. A part that \
             is everything wants the whole field, and one that is nothing takes it out.\n\n\
             # Errors\n\n`AllocError` when the default allocator gives no memory, leaving this \
             selector unchanged."
          )]
          pub fn $set(
            &mut self,
            part: $part,
          ) -> ::core::result::Result<(), $crate::alloc::AllocError> {
            self.$set_in(part, $crate::alloc::global())
          }
        )*
      }
    };
  };
  (
    @traits $held:ident $name:ident [$($arg:tt)*] [$($g:tt)*] $bytes:literal {
      $($field:ident $want:ident: $part:ty = $place:literal),*
    }
  ) => {
    impl<$($g)*> ::core::clone::Clone for $name<$($arg)*> {
      fn clone(&self) -> Self {
        Self {
          __places: self.__places,
          $($field: ::core::clone::Clone::clone(&self.$field),)*
          __of: ::core::marker::PhantomData,
        }
      }
    }

    impl<$($g)*> ::core::cmp::PartialEq for $name<$($arg)*> {
      #[inline]
      fn eq(&self, other: &Self) -> ::core::primitive::bool {
        self.__places == other.__places $(&& self.$field == other.$field)*
      }
    }

    impl<$($g)*> ::core::cmp::Eq for $name<$($arg)*> {}

    impl<$($g)*> ::core::hash::Hash for $name<$($arg)*> {
      fn hash<__H: ::core::hash::Hasher>(&self, state: &mut __H) {
        ::core::hash::Hash::hash(&self.__places, state);
        $(::core::hash::Hash::hash(&self.$field, state);)*
      }
    }

    impl<$($g)*> $crate::selector::Selector for $name<$($arg)*> {
      const ALL: Self = Self::__whole($crate::selector::Places::ALL);

      $crate::message_selector!(@held $held);

      #[inline]
      fn is_all(&self) -> ::core::primitive::bool {
        self.__places.is_all()
      }

      #[inline]
      fn is_none(&self) -> ::core::primitive::bool {
        self.__places.is_none()
      }

      fn merge(&mut self, other: Self) {
        if self.__places.is_all() {
          return;
        }
        if other.__places.is_all() {
          *self = <Self as $crate::selector::Selector>::ALL;
          return;
        }
        $($crate::selector::merge_field::<$part, _>(
          self.__places.has($place),
          &mut self.$field,
          other.__places.has($place),
          other.$field,
        );)*
        self.__places = self.__places.or(other.__places);
      }

      fn flip(&mut self) {
        if self.__places.is_all() {
          *self = Self::none();
          return;
        }
        $(
          let wanted = self.__places.has($place);
          self.__places = if $crate::selector::flip_field::<$part, _>(wanted, &mut self.$field) {
            self.__places.with($place)
          } else {
            self.__places.without($place)
          };
        )*
      }

      fn is_subset_of(&self, wider: &Self) -> ::core::primitive::bool {
        wider.__places.is_all()
          || (self.__places.is_subset_of(wider.__places)
            $(&& $crate::selector::within(self.$want(), wider.$want()))*)
      }
    }

    /// Prints the names of the fields, and behind a name the part of it that is wanted.
    impl<$($g)*> ::core::fmt::Debug for $name<$($arg)*> {
      fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        if self.__places.is_all() {
          return f.write_str("everything");
        }
        let mut fields = f.debug_set();
        $($crate::selector::show_field(&mut fields, ::core::stringify!($field), self.$want());)*
        fields.finish()
      }
    }
  };
}
