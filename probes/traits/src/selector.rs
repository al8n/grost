//! What is wanted of a value, in memory. No flavor is named here: `selector_bytes` has the bytes,
//! and they are the same under each.
//!
//! The selector of a message has one bit for each field, at the field's place, and beside the bits
//! the selector of what each field holds. A place is the rank of the field's tag among all the tags
//! that the message has, or once had.
use core::{fmt::Debug, hash::Hash};
use std::borrow::Cow;

pub use places::Places;

/// What is wanted of a value.
///
/// `()` is the selector of a leaf. A leaf has no parts to choose from, and whether it is wanted at
/// all is a bit in the selector of the message around it.
pub trait Selector: Clone + Eq + Hash + Debug {
  /// Everything, what a later version of the type adds included.
  const ALL: Self;
  /// Whether this is the selector of a leaf.
  const LEAF: bool = false;
  /// How the selector of a message holds this one, for one of its fields.
  type Held: Held<Self>;

  fn is_all(&self) -> bool;
  /// Whether nothing is wanted. The selector of a leaf cannot say so.
  fn is_none(&self) -> bool;
  /// Adds what `other` wants.
  fn merge(&mut self, other: &Self);
  /// Whether `wider` wants all that this one does. One selection is one value, so if it does,
  /// adding this one changes nothing.
  fn is_subset_of(&self, wider: &Self) -> bool {
    let mut both = wider.clone();
    both.merge(self);
    both == *wider
  }
}
impl Selector for () {
  const ALL: Self = ();
  const LEAF: bool = true;
  type Held = ();
  fn is_all(&self) -> bool {
    true
  }
  fn is_none(&self) -> bool {
    false
  }
  fn merge(&mut self, _: &Self) {}
}

/// What is wanted of one field.
#[derive(PartialEq, Eq, Debug)]
pub enum Want<'s, S> {
  Nothing,
  /// All of it, what a later version adds included.
  Everything,
  /// Neither of the two.
  Part(&'s S),
}
impl<S> Clone for Want<'_, S> {
  fn clone(&self) -> Self {
    *self
  }
}
impl<S> Copy for Want<'_, S> {}
impl<'s, S: Selector> Want<'s, S> {
  /// From the field's bit, and from what stands beside it.
  pub fn of(wanted: bool, held: &'s impl Held<S>) -> Self {
    if !wanted {
      return Self::Nothing;
    }
    held.part().map_or(Self::Everything, Self::Part)
  }
  pub fn is_nothing(self) -> bool {
    matches!(self, Self::Nothing)
  }
  pub fn is_everything(self) -> bool {
    matches!(self, Self::Everything)
  }
  /// The selector that the value is read through. Nobody asks for that of a field that is not
  /// wanted.
  pub fn through(self) -> Cow<'s, S> {
    match self {
      Self::Part(part) => Cow::Borrowed(part),
      Self::Nothing | Self::Everything => Cow::Owned(S::ALL),
    }
  }
}

/// How the selector of a message holds the one of a field.
///
/// `WHOLE` stands beside the bit of a field that is wanted whole, and beside a bit that is not set.
/// So a part is there only where a field is wanted in part, nothing hides beside a bit that is not
/// set, and two selectors that want the same are equal.
pub trait Held<S>: Clone + Eq + Hash + Debug {
  const WHOLE: Self;
  fn part(&self) -> Option<&S>;
  fn part_mut(&mut self) -> Option<&mut S>;
  /// `part` is neither nothing nor everything.
  fn hold(part: S) -> Self;
}
/// As it is.
impl<S: Selector> Held<S> for S {
  const WHOLE: Self = S::ALL;
  fn part(&self) -> Option<&S> {
    if self.is_all() { None } else { Some(self) }
  }
  fn part_mut(&mut self) -> Option<&mut S> {
    if self.is_all() { None } else { Some(self) }
  }
  fn hold(part: S) -> Self {
    part
  }
}
/// Behind a pointer. So a message can contain itself, and the selector of a message stays small
/// however many others a schema connects it to.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Part<S>(Option<Box<S>>);
impl<S: Selector> Held<S> for Part<S> {
  const WHOLE: Self = Self(None);
  fn part(&self) -> Option<&S> {
    self.0.as_deref()
  }
  fn part_mut(&mut self) -> Option<&mut S> {
    self.0.as_deref_mut()
  }
  fn hold(part: S) -> Self {
    Self(Some(Box::new(part)))
  }
}
/// Picks one of the two. A selector that is nothing but bits, because each field of its message is
/// a leaf, is held as it is.
pub struct Choice<const BITS_ALONE: bool>;
pub trait Choose<S> {
  type Held;
}
impl<S> Choose<S> for Choice<true> {
  type Held = S;
}
impl<S> Choose<S> for Choice<false> {
  type Held = Part<S>;
}

/// Adds what `theirs` wants of a field to what `mine` holds of it. `wanted`: the field's bit.
pub fn merge_field<S: Selector, H: Held<S>>(wanted: bool, mine: &mut H, theirs: Want<'_, S>) {
  match theirs {
    Want::Nothing => {}
    Want::Everything => *mine = H::WHOLE,
    Want::Part(part) if !wanted => *mine = H::hold(part.clone()),
    Want::Part(part) => {
      if let Some(mine) = mine.part_mut() {
        mine.merge(part)
      }
    }
  }
}

/// What a generator writes for a message that names no flavor: the index of its fields, and its
/// selector. It is given the place of each field and the selector of its type, and it never asks
/// which of them is a leaf's.
///
/// `[S]` is the selector of the message's type parameter. The number behind the index is that of the
/// bytes in the set of places: `n / 8 + 1` for `n` places.
#[macro_export]
macro_rules! message_selector {
  ($name:ident [$($s:ident)?] $index:ident $bytes:literal {
    $($field:ident $set:ident: $part:ty = $variant:ident $place:literal),* $(,)?
  }) => {
    /// The fields, by their places.
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
    #[repr(u32)]
    pub enum $index {
      $($variant = $place),*
    }
    impl From<$index> for u32 {
      fn from(i: $index) -> u32 {
        i as u32
      }
    }
    // One bit is past the last place.
    const _: () = assert!($($place < $bytes * 8 - 1 &&)* true);

    #[derive(Clone, PartialEq, Eq, Hash, Debug)]
    pub struct $name<$($s: $crate::selector::Selector)?> {
      places: $crate::selector::Places<$bytes>,
      $($field: <$part as $crate::selector::Selector>::Held,)*
    }
    impl<$($s: $crate::selector::Selector)?> $name<$($s)?> {
      pub const NONE: Self = Self {
        places: $crate::selector::Places::NOTHING,
        $($field: <<$part as $crate::selector::Selector>::Held as $crate::selector::Held<$part>>::WHOLE,)*
      };
      /// The fields that this version has.
      const KNOWN: $crate::selector::Places<$bytes> = $crate::selector::Places::of(&[$($place),*]);

      /// These fields, each of them whole.
      pub const fn of(fields: &[$index]) -> Self {
        let (mut places, mut i) = ($crate::selector::Places::NOTHING, 0);
        while i < fields.len() {
          places = places.with(fields[i] as u32);
          i += 1;
        }
        Self {
          places,
          $($field: <<$part as $crate::selector::Selector>::Held as $crate::selector::Held<$part>>::WHOLE,)*
        }
      }
      /// Whether anything of the field is wanted.
      pub const fn contains(&self, field: $index) -> bool {
        self.places.has(field as u32)
      }
      /// Adds all of the field.
      pub fn insert(&mut self, field: $index) {
        self.places = self.places.with(field as u32);
        self.widen(field)
      }
      /// Takes the field out. What is left names each field: *everything* but one is no longer what
      /// a later version adds.
      pub fn remove(&mut self, field: $index) {
        self.places = self.named().without(field as u32);
        self.widen(field)
      }
      fn named(&self) -> $crate::selector::Places<$bytes> {
        if self.places.is_everything() {
          Self::KNOWN
        } else {
          self.places
        }
      }
      fn widen(&mut self, field: $index) {
        match field {
          $($index::$variant => {
            self.$field = <<$part as $crate::selector::Selector>::Held as $crate::selector::Held<$part>>::WHOLE
          })*
        }
      }
      $(
        pub fn $field(&self) -> $crate::selector::Want<'_, $part> {
          $crate::selector::Want::of(self.places.has($place), &self.$field)
        }
        /// Exactly this of the field, and no more.
        pub fn $set(&mut self, part: $part) {
          if <$part as $crate::selector::Selector>::is_all(&part) {
            self.insert($index::$variant)
          } else if <$part as $crate::selector::Selector>::is_none(&part) {
            self.remove($index::$variant)
          } else {
            self.places = self.named().with($place);
            self.$field = <<$part as $crate::selector::Selector>::Held as $crate::selector::Held<$part>>::hold(part)
          }
        }
      )*
    }
    impl<$($s: $crate::selector::Selector)?> $crate::selector::Selector for $name<$($s)?> {
      const ALL: Self = Self {
        places: $crate::selector::Places::EVERYTHING,
        $($field: <<$part as $crate::selector::Selector>::Held as $crate::selector::Held<$part>>::WHOLE,)*
      };
      type Held = $crate::held!([$($s)?] $($part),*);
      fn is_all(&self) -> bool {
        self.places.is_everything()
      }
      fn is_none(&self) -> bool {
        self.places.is_nothing()
      }
      fn merge(&mut self, other: &Self) {
        if self.places.is_everything() {
          return;
        }
        if other.places.is_everything() {
          *self = <Self as $crate::selector::Selector>::ALL;
          return;
        }
        $($crate::selector::merge_field(self.places.has($place), &mut self.$field, other.$field());)*
        self.places = self.places.or(other.places);
      }
    }

    // What is sent. The two traits are apart from the one above, because a flavor may have no bytes
    // for a selector.
    impl<$($s: $crate::selector_bytes::WireSelector)?> $crate::selector_bytes::WireSelector for $name<$($s)?> {
      fn write(&self, out: &mut Vec<u8>) {
        $crate::selector_bytes::write_message(self, out)
      }
      fn read(r: &mut $crate::groto::Reader<'_>, depth: u32) -> Result<Self, $crate::grost::DecodeError> {
        $crate::selector_bytes::read_message(r, depth)
      }
    }
    impl<$($s: $crate::selector_bytes::WireSelector)?> $crate::selector_bytes::Fields for $name<$($s)?> {
      const NOTHING: Self = Self::NONE;
      fn places(&self) -> impl Iterator<Item = u32> {
        self.places.iter()
      }
      fn each(&self, visit: &mut impl $crate::selector_bytes::Visit) {
        $(visit.field(self.$field());)*
      }
      fn insert_place(&mut self, place: u32) {
        match place {
          $($place => self.insert($index::$variant),)*
          _ => {}
        }
      }
      fn read_part(
        &mut self,
        place: u32,
        r: &mut $crate::groto::Reader<'_>,
        depth: u32,
      ) -> Result<bool, $crate::grost::DecodeError> {
        match place {
          $($place => self.$set($crate::selector_bytes::read_inside(r, depth)?),)*
          _ => return Ok(false),
        }
        Ok(true)
      }
    }
  };
}
/// How the selector of a message with these fields is held by another one. Under a type parameter
/// nobody can say here whether every field is a leaf.
#[macro_export]
macro_rules! held {
  ([] $($part:ty),*) => {
    <$crate::selector::Choice<{ true $(&& <$part as $crate::selector::Selector>::LEAF)* }>
      as $crate::selector::Choose<Self>>::Held
  };
  ([$s:ident] $($part:ty),*) => {
    $crate::selector::Part<Self>
  };
}
