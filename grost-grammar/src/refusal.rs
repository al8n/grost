//! Why words are refused, and every text a user reads.

use core::fmt;

use crate::{item::Repr, layer::LeafWord, places::Carrier};

/// Why the words were refused, and where. [`Display`](fmt::Display) gives the text, which may change
/// in any release.
///
/// What a refusal holds is the crate's own, so that a case can change what it carries:
///
/// ```compile_fail
/// use grost_grammar::RefusalKind;
/// ```
///
/// So is the program that wrote the words, which each function knows by itself:
///
/// ```compile_fail
/// use grost_grammar::Front;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal<S> {
  kind: RefusalKind,
  span: S,
}

impl<S> Refusal<S> {
  /// A refusal of `kind`, at `span`.
  pub(crate) const fn new(kind: RefusalKind, span: S) -> Self {
    Self { kind, span }
  }

  /// Where.
  pub const fn span(&self) -> &S {
    &self.span
  }
}

impl<S> fmt::Display for Refusal<S> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(&self.kind, f)
  }
}

impl<S: fmt::Debug> std::error::Error for Refusal<S> {}

/// Where a word stands, for the list of words that may stand there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
  /// A field of a Rust type.
  RustField,
  /// A field of a schema type.
  SchemaField,
  /// Inside a layer of a Rust field's type.
  RustLayer,
  /// Inside a layer of a schema field's type.
  SchemaLayer,
  /// A type in Rust.
  Type,
  /// A type in a schema.
  SchemaType,
  /// A value of an enum.
  Value,
  /// A member of a union.
  Member,
}

impl Place {
  const fn takes(self) -> &'static str {
    match self {
      Self::RustField => {
        "A field takes: `tag`, `skip`, `stream`, `presence`, `json`, `default`, `borrow`, \
         `keep_source`, `nullable`, `list`, `set`, `map`, `bytes`, `string`, `wire`, `packed` and `as`"
      }
      Self::SchemaField => {
        "A field takes: `tag`, `stream`, `presence`, `inline`, `keepSource`, `args`, `nullable`, \
         `list`, `set`, `map`, `wire` and `packed`"
      }
      Self::RustLayer => {
        "A layer takes: `nullable`, `list`, `set`, `map`, `bytes`, `string`, `wire`, `packed` \
         and `as`"
      }
      Self::SchemaLayer => "A layer takes: `nullable`, `list`, `set`, `map`, `wire` and `packed`",
      Self::Type => {
        "A type takes: `flavors`, `lazy`, `unknown_inline`, `crate`, `id`, `repr`, \
         `reserved`, `keep_source`, `interface`, `implementors`, `allocator` and `needs`"
      }
      Self::SchemaType => {
        "A type takes: `reserved`, `unknownInline`, `keepSource`, `repr` and `nonExhaustive`"
      }
      Self::Value => "A value takes: `number` and `unknown`",
      Self::Member => "A member takes: `number` and `unknown`",
    }
  }
}

/// The kind of value that a word takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Takes {
  /// A number. The field is one that the word accepts.
  Number(u32),
  /// Nothing.
  Nothing,
  /// A word. The field is one that the word accepts.
  Word(&'static str),
  /// A string. The field is one that the word accepts.
  Quoted(&'static str),
  /// A path.
  Path,
  /// Nothing, or words in parentheses.
  Layers,
  /// Words in parentheses.
  Group,
  /// Types in parentheses.
  Types,
  /// Numbers in parentheses.
  Numbers,
  /// Nothing, a type parameter, or a path.
  Allocator,
}

/// A layer whose inside is one leaf, and is never null.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holder {
  /// The key of a map.
  Key,
  /// The element of a set.
  Element,
}

/// What an `unknown` variant opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Opened {
  /// An enum, whose numbers have this type.
  Enum(Repr),
  /// A union.
  Union,
}

/// A word of a type that the type's form does not take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeWordFault {
  /// `id` on an enum.
  IdOnEnum,
  /// `lazy` on an enum.
  LazyOnEnum,
  /// `id` on a union.
  IdOnUnion,
  /// `id` beside `interface`.
  IdOnInterface,
  /// `interface` on an enum or a union.
  InterfaceOnEnum,
  /// `implementors(..)` without `interface`.
  ImplementorsWithoutInterface,
  /// `repr` on anything but an enum.
  ReprOffEnum,
  /// `reserved` on an enum.
  ReservedOnEnum,
  /// `nonExhaustive` on a message or an interface.
  NonExhaustiveOffEnum,
  /// `allocator` on an enum.
  AllocatorOnEnum,
  /// `needs(..)` on an enum.
  NeedsOnEnum,
  /// `needs(..)` without `allocator`.
  NeedsWithoutAllocator,
  /// `needs(..)` beside a concrete `allocator = Path`.
  NeedsWithFixedAllocator,
}

/// Why words were refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RefusalKind {
  /// A word that does not stand here.
  UnknownWord(String, Place),
  /// A bare `name`.
  BareName,
  /// `inline` in Rust, with the size it gave.
  InlineInRust(Option<i128>),
  /// A word that stands twice.
  Twice(String),
  /// A field without a tag, where the binary flavor needs one. Its name, and whether Rust wrote
  /// it, which says how to mend it.
  MissingTag(String, bool),
  /// A tag outside its range.
  TagRange,
  /// A tag that another field has. The tag and that field.
  TagTaken(u32, String),
  /// A word beside `skip`, and the tag among the words.
  SkipNotAlone(Option<u32>),
  /// Two leaf words on one layer. The first.
  TwoLeafWords(LeafWord),
  /// A word that describes an integer, on a layer that is a leaf.
  IntegerWordOnLeaf(&'static str, LeafWord),
  /// `bytes` or `string` beside `as`.
  LeafBesideProxy,
  /// A value of `wire` that does not exist.
  UnknownWire,
  /// A value of `packed` other than `varint`.
  UnknownPacked,
  /// Two layer words on one layer. The first.
  TwoLayerWords(&'static str),
  /// A word beside a layer word, which describes what is inside that layer.
  DescribesInside {
    /// The word.
    word: String,
    /// The layer that is written beside it.
    layer: &'static str,
    /// How the word is written inside the layer.
    written: String,
  },
  /// `nullable` directly inside `nullable`.
  NullableInNullable,
  /// `nullable` directly inside `presence`.
  NullableInPresence,
  /// A word of a field inside a layer.
  FieldWordInLayer(String),
  /// `key` or `value` anywhere but in `map(..)`.
  OutsideMap(String),
  /// `stream` on something that is no list, set or map.
  StreamOfNoContainer,
  /// The short form of `packed` on a map.
  PackedBesideMap,
  /// A word in `map(..)` other than `key` and `value`.
  MapTakesKeyAndValue,
  /// A layer word in a map's key or in a set's element.
  NotALeaf(Holder),
  /// A word that describes a type parameter. Its name.
  Parameter(String),
  /// `stream` on a type parameter. Its name.
  StreamParameter(String),
  /// A word that describes an element that is a type parameter.
  ElementParameter {
    /// The parameter.
    name: String,
    /// The type that holds it, where it has a name.
    container: Option<String>,
  },
  /// `json(..)` on a type without the json flavor.
  NoJsonFlavor,
  /// A word about the binary form on a type without a binary flavor.
  NoBinaryFlavor(String),
  /// A word without its value, or with one it does not take.
  WrongValue(String, Takes),
  /// A word that asks for a form that a type with borrowed fields does not have.
  BorrowedForm {
    /// The word.
    word: String,
    /// The type's name.
    name: String,
  },
  /// A field that borrows, in a type without a lifetime parameter. The type's name.
  BorrowsWithoutLifetime(String),
  /// `borrow` on a field that holds no `Cow`.
  BorrowOfNoCow,
  /// `borrow` on a `Cow<'static, ..>`.
  BorrowOfStaticCow,
  /// A struct without named fields, or a `union`.
  NoNamedFields,
  /// Empty variants beside full ones.
  MixedVariants,
  /// A value or a member without a number. The variant, and whether Rust wrote it.
  MissingNumber(String, bool),
  /// A number that another variant has. The number and that variant.
  NumberTaken(i64, String),
  /// An enum's number that the type of its numbers does not hold.
  EnumNumberRange {
    /// The enum's name.
    name: String,
    /// The type of its numbers.
    repr: Repr,
    /// The types that hold every number of the enum.
    holders: Vec<Repr>,
  },
  /// A value of `repr` that is no type of an enum's numbers.
  UnknownRepr,
  /// An `unknown` variant that holds another integer than the enum's numbers are.
  UnknownVariantType {
    /// The enum's name.
    name: String,
    /// The type of its numbers.
    repr: Repr,
  },
  /// A union's number below one.
  MemberNumberZero,
  /// A union's number above its range.
  MemberNumberRange,
  /// An open enum, or union, without an `unknown` variant.
  NoUnknownVariant(Opened),
  /// An `unknown` variant on a closed enum, or union.
  UnknownOnClosed {
    /// Whether the type is a union.
    union: bool,
  },
  /// A second `unknown` variant, or one that holds the wrong number of things.
  UnknownVariantShape(Opened),
  /// A number on the `unknown` variant.
  NumberOnUnknownVariant,
  /// `unknown_inline` on an enum or a union.
  UnknownInlineMisplaced {
    /// The word, as it was written.
    word: String,
    /// Whether the type is a union.
    union: bool,
  },
  /// `keep_source` on an enum or a union. The word, as it was written.
  KeepSourceMisplaced(String),
  /// `keep_source` on a field that is no list, set or map.
  KeepsNothing,
  /// `keep_source` on a list that is copied in one go without it.
  CopiedAlready,
  /// `keep_source` on a list of messages.
  CopiedEach,
  /// `default` beside `presence`.
  DefaultBesidePresence,
  /// `default` on a field whose type is a type parameter. Its name.
  DefaultOfParameter(String),
  /// `args` on what has no arguments. The field's name.
  NoArguments(String),
  /// `default` in a directive.
  SchemaDefault,
  /// A number that the type reserves, on a field or a member.
  Reserved(u32, Carrier),
  /// A number that stands twice in `reserved`.
  ReservedTwice(u32),
  /// `reserved` on a type whose fields, or members, have no number.
  ReservedWithoutTags(Carrier),
  /// A field, or a member, without a number beside one that has one.
  SomeWithout {
    /// What carries the numbers.
    carrier: Carrier,
    /// The one without.
    without: String,
    /// One that has a number.
    with: String,
  },
  /// A type parameter as a member of a union or an interface. Its name, and whether Rust wrote
  /// it.
  ParameterMember(String, bool),
  /// `allocator = A`, where no kept field or union member names `A`.
  UnusedAllocatorParameter(String, Carrier),
  /// A type parameter named directly in `needs(..)`.
  ParameterNeed(String),
  /// A type's id outside its range.
  IdRange,
  /// A word of a type that the type's form does not take.
  MisplacedTypeWord(TypeWordFault),
  /// A flavor that does not exist, an empty list of flavors, or one flavor twice.
  UnknownFlavor,
  /// A number that is no handle size.
  HandleSize(i128),
  /// `presence` on a type that is no input.
  PresenceOffInput,
  /// Two items that would give one name to two types. The name.
  NameClash(String),
  /// Something other than a word, where a word was due.
  ExpectedWord,
  /// Something other than a value.
  ExpectedValue,
  /// Something other than `,` after a word and its value.
  UnexpectedToken,
  /// `#[grost = ..]`.
  AttributeForm,
  /// Words nested further than any field's type.
  TooDeep,
  /// `#[grost(..)]` somewhere other than a type, a field or a variant.
  MisplacedAttribute,
}

impl fmt::Display for RefusalKind {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::UnknownWord(word, place) => write!(f, "unknown word `{word}`. {}", place.takes()),
      Self::BareName => f.write_str("grost has no `name`. A name in JSON is `json(name = \"..\")`"),
      Self::InlineInRust(size) => {
        f.write_str("the field's type says how much it holds inline. Write `packvec::BytesN<")?;
        match size {
          Some(size) => write!(f, "{size}")?,
          None => f.write_str("N")?,
        }
        f.write_str(">`")
      }
      Self::Twice(word) => write!(f, "`{word}` stands twice"),
      Self::MissingTag(field, rust) => {
        write!(
          f,
          "the field `{field}` has no tag, and the binary flavor needs one"
        )?;
        if *rust {
          f.write_str(": `tag = N`")?;
        }
        Ok(())
      }
      Self::TagRange => f.write_str("a tag runs from 1 to 536870911"),
      Self::TagTaken(tag, field) => write!(f, "tag {tag} belongs to the field `{field}`"),
      Self::SkipNotAlone(tag) => {
        f.write_str("`skip` stands alone")?;
        if let Some(tag) = tag {
          write!(
            f,
            ". If the field had tag {tag} until now, write `reserved({tag})` at the type"
          )?;
        }
        Ok(())
      }
      Self::TwoLeafWords(first) => write!(
        f,
        "a layer has one leaf word, and this one has `{}`",
        first.written()
      ),
      Self::IntegerWordOnLeaf(word, leaf) => write!(
        f,
        "`{word}` describes an integer, and this layer is `{}`",
        leaf.written()
      ),
      Self::LeafBesideProxy => f.write_str("the type that `as` names says what it is"),
      Self::UnknownWire => {
        f.write_str("`wire` is `varint`, `fixed32`, `fixed64`, `fixed128` or `fixed256`")
      }
      Self::UnknownPacked => {
        f.write_str("`packed` takes `varint` alone. Without it an integer has its natural width")
      }
      Self::TwoLayerWords(first) => write!(
        f,
        "a layer is one of `nullable`, `list`, `set` and `map`, and this one is a `{first}`"
      ),
      Self::DescribesInside {
        word,
        layer,
        written,
      } => write!(
        f,
        "`{word}` describes what is inside the {layer}. Write `{written}`"
      ),
      Self::NullableInNullable => {
        f.write_str("there is one null on the wire. For three states see `presence(..)`")
      }
      Self::NullableInPresence => f.write_str("`presence` has a null of its own"),
      Self::FieldWordInLayer(word) => {
        write!(f, "`{word}` stands at the field, and not inside a layer")
      }
      Self::OutsideMap(word) => write!(f, "`{word}` stands in `map(..)`"),
      Self::StreamOfNoContainer => f.write_str("only a list, a set or a map comes as a stream"),
      Self::PackedBesideMap => f.write_str(
        "a map has two packed elements. Write `map(key(packed = varint))`, \
         `map(value(packed = varint))`, or both",
      ),
      Self::MapTakesKeyAndValue => f.write_str("a map takes `key(..)` and `value(..)`"),
      Self::NotALeaf(Holder::Key) => f.write_str("a map's key is a leaf, and is never null"),
      Self::NotALeaf(Holder::Element) => {
        f.write_str("a set's element is a leaf, and is never null")
      }
      Self::Parameter(name) => write!(
        f,
        "`{name}` is a type parameter. The type that fills it says how it is sent"
      ),
      Self::StreamParameter(name) => write!(
        f,
        "`{name}` is a type parameter. The type that fills it says how it is sent, and in this \
         version a list that fills it is sent in one piece"
      ),
      Self::ElementParameter { name, container } => {
        write!(
          f,
          "the element is the type parameter `{name}`, which can be any type"
        )?;
        match container {
          Some(container) => write!(
            f,
            ". If this `{container}` is a container of your own that holds something else, name it \
             by an alias: `type Ids<{name}> = my::{container}<{name}>`"
          ),
          None => Ok(()),
        }
      }
      Self::NoJsonFlavor => {
        f.write_str("this type has no json flavor. Write `flavors(groto, json)`")
      }
      Self::NoBinaryFlavor(word) => write!(
        f,
        "`{word}` describes the binary form, and this type has no binary flavor"
      ),
      Self::WrongValue(word, takes) => match takes {
        Takes::Number(example) => {
          write!(f, "`{word}` takes a number: `{word} = {example}`")
        }
        Takes::Nothing => write!(f, "`{word}` takes no value"),
        Takes::Word(example) => write!(f, "`{word}` takes a word: `{word} = {example}`"),
        Takes::Quoted(example) => {
          write!(f, "`{word}` takes a string: `{word}: \"{example}\"`")
        }
        Takes::Path => write!(f, "`{word}` takes a path: `{word} = some::path`"),
        Takes::Layers => write!(
          f,
          "`{word}` takes nothing, or words in parentheses: `{word}(..)`"
        ),
        Takes::Group => write!(f, "`{word}` takes words in parentheses: `{word}(..)`"),
        Takes::Numbers => write!(f, "`{word}` takes numbers in parentheses: `{word}(3, 7)`"),
        Takes::Types => write!(
          f,
          "`{word}` takes types in parentheses: `{word}(User, Post)`"
        ),
        Takes::Allocator => write!(
          f,
          "`{word}` takes nothing, a type parameter, or a path: `{word}`, `{word} = A`, or \
           `{word} = some::Lane`"
        ),
      },
      Self::BorrowedForm { word, name } => write!(
        f,
        "`{word}` asks for a form that a type with borrowed fields does not have. Write `{name}` \
         with owned fields: grost generates it from that type"
      ),
      Self::BorrowsWithoutLifetime(name) => write!(
        f,
        "`{name}` has no lifetime, and this borrows. Write a type that owns, such as `String`, or \
         give the type a lifetime: `{name}<'a>`, and `'a` here"
      ),
      Self::BorrowOfNoCow => f.write_str(
        "`borrow` stands on a field that holds a `Cow`, which owns what is read without the word",
      ),
      Self::BorrowOfStaticCow => f.write_str(
        "a `Cow<'static, ..>` has no lifetime to borrow for. Write `Cow<'a, ..>`, with a lifetime \
         of the type",
      ),
      Self::NoNamedFields => {
        f.write_str("a message has named fields. For a type around one number, see `grost::leaf!`")
      }
      Self::MixedVariants => {
        f.write_str("an enum has empty variants, and a union has one message in each")
      }
      Self::MissingNumber(variant, rust) => {
        write!(f, "`{variant}` has no number")?;
        if *rust {
          f.write_str(": `number = N`")?;
        }
        Ok(())
      }
      Self::NumberTaken(number, variant) => {
        write!(f, "number {number} belongs to `{variant}`")
      }
      Self::EnumNumberRange {
        name,
        repr,
        holders,
      } => {
        let range = repr.range();
        write!(
          f,
          "a number of `{name}` runs from {} to {}, because its numbers are `{}`",
          range.start(),
          range.end(),
          repr.written()
        )?;
        if holders.is_empty() {
          return Ok(());
        }
        f.write_str(". ")?;
        for (index, holder) in holders.iter().enumerate() {
          let separator = match index {
            0 => "",
            _ if index + 1 == holders.len() => " or ",
            _ => ", ",
          };
          write!(f, "{separator}`repr = {}`", holder.written())?;
        }
        f.write_str(" holds every number of this enum")
      }
      Self::UnknownRepr => {
        f.write_str("the numbers of an enum are `u8`, `u16`, `u32`, `i8`, `i16` or `i32`")
      }
      Self::UnknownVariantType { name, repr } => write!(
        f,
        "the numbers of `{name}` are `{}`, so its `unknown` variant holds one `{}`",
        repr.written(),
        repr.written()
      ),
      Self::MemberNumberZero => f.write_str("members are numbered from 1"),
      Self::MemberNumberRange => f.write_str("a member's number runs from 1 to 4294967295"),
      Self::NoUnknownVariant(Opened::Enum(repr)) => write!(
        f,
        "an open enum needs a variant for the numbers it does not list: \
         `#[grost(unknown)] Unknown({})`",
        repr.written()
      ),
      Self::NoUnknownVariant(Opened::Union) => f.write_str(
        "an open union needs a variant for the numbers it does not list: \
         `#[grost(unknown)] Unknown(u32, Bytes)`",
      ),
      Self::UnknownOnClosed { union } => write!(
        f,
        "this {} is closed. `#[non_exhaustive]` opens it",
        if *union { "union" } else { "enum" }
      ),
      Self::UnknownVariantShape(Opened::Enum(repr)) => write!(
        f,
        "an enum has one `unknown` variant, and it holds one `{}`",
        repr.written()
      ),
      Self::UnknownVariantShape(Opened::Union) => {
        f.write_str("a union has one `unknown` variant, and it holds a `u32` and its bytes")
      }
      Self::NumberOnUnknownVariant => f.write_str("the `unknown` variant has no number"),
      Self::UnknownInlineMisplaced { word, union } => {
        let kind = if *union { "a union" } else { "an enum" };
        write!(
          f,
          "`{word}` is about the fields that a message does not know, and {kind} has no fields"
        )
      }
      Self::KeepSourceMisplaced(word) => {
        write!(f, "`{word}` is a word of a message, or of a field")
      }
      Self::KeepsNothing => f.write_str("only a list, a set or a map keeps its source"),
      Self::CopiedAlready => f.write_str("such a list is copied in one go already"),
      Self::CopiedEach => f.write_str("each message of such a list is copied in one go already"),
      Self::DefaultBesidePresence => {
        f.write_str("with a default nothing is absent. Write `Option` in the place of `Presence`")
      }
      Self::DefaultOfParameter(name) => write!(
        f,
        "`{name}` is a type parameter. Only a field whose type is known here has a default"
      ),
      Self::NoArguments(field) => write!(f, "`{field}` has no arguments"),
      Self::SchemaDefault => {
        f.write_str("a schema writes a default behind the type: `first: i32! = 10`")
      }
      Self::Reserved(number, carrier) => write!(
        f,
        "{number} is reserved: a {} had it once",
        match carrier {
          Carrier::Fields => "field",
          Carrier::Members => "member",
        }
      ),
      Self::ReservedTwice(number) => write!(f, "{number} stands twice in `reserved`"),
      Self::ReservedWithoutTags(Carrier::Fields) => f.write_str(
        "`reserved` keeps the tags of fields that are gone, and no field of this type has a tag",
      ),
      Self::ReservedWithoutTags(Carrier::Members) => f.write_str(
        "`reserved` keeps the numbers of members that are gone, and no member of this type has a \
         number",
      ),
      Self::SomeWithout {
        carrier,
        without,
        with,
      } => {
        let (carrier, number) = match carrier {
          Carrier::Fields => ("field", "tag"),
          Carrier::Members => ("member", "number"),
        };
        write!(
          f,
          "the {carrier} `{without}` has no {number}, and `{with}` has one. Write one at each \
           {carrier}, or at none"
        )
      }
      Self::ParameterMember(name, rust) => {
        f.write_str("a member is a message")?;
        if *rust {
          write!(
            f,
            ". Wrap the parameter in one: `struct Left<{name}> {{ value: {name} }}`"
          )?;
        }
        Ok(())
      }
      Self::UnusedAllocatorParameter(name, carrier) => write!(
        f,
        "no {} takes memory from `{name}`. Take the parameter away, and write `#[grost(allocator)]`",
        match carrier {
          Carrier::Fields => "field",
          Carrier::Members => "member",
        }
      ),
      Self::ParameterNeed(name) => write!(
        f,
        "`{name}` is a type parameter. `needs(..)` names concrete field types, not parameters of \
         this type"
      ),
      Self::IdRange => f.write_str("a type's id runs from 1 to 4294967295"),
      Self::MisplacedTypeWord(fault) => f.write_str(match fault {
        TypeWordFault::IdOnEnum => "`id` belongs to a message, and an enum has none",
        TypeWordFault::LazyOnEnum => {
          "`lazy` asks for the lazy shapes of a message, and an enum has none"
        }
        TypeWordFault::IdOnUnion => "`id` belongs to a message, and a union has none",
        TypeWordFault::IdOnInterface => {
          "an interface has no `id`: each message that implements it has its own"
        }
        TypeWordFault::InterfaceOnEnum => {
          "`interface` marks a struct of common fields, and not an enum"
        }
        TypeWordFault::ReprOffEnum => {
          "`repr` is the type of an enum's numbers, and only an enum has them"
        }
        TypeWordFault::ReservedOnEnum => {
          "an enum's numbers have no places, so nothing has to be reserved"
        }
        TypeWordFault::NonExhaustiveOffEnum => "`nonExhaustive` opens an enum or a union",
        TypeWordFault::ImplementorsWithoutInterface => {
          "`implementors(..)` names the types of an interface: write `interface` beside it"
        }
        TypeWordFault::AllocatorOnEnum => {
          "`allocator` is for a type that may hold memory, and an enum is read under every \
           allocator already"
        }
        TypeWordFault::NeedsOnEnum => {
          "`needs(..)` carries allocator bounds forward, and an enum is read under every \
           allocator already"
        }
        TypeWordFault::NeedsWithoutAllocator => {
          "`needs(..)` carries allocator bounds forward: write `allocator` or `allocator = A` \
           beside it"
        }
        TypeWordFault::NeedsWithFixedAllocator => {
          "`needs(..)` carries bounds over an allocator parameter, and this type names a fixed \
           allocator"
        }
      }),
      Self::UnknownFlavor => f.write_str("the flavors are `groto` and `json`"),
      Self::HandleSize(size) => handle_size(*size, f),
      Self::PresenceOffInput => f.write_str("only an input says whether a field was given"),
      Self::NameClash(name) => write!(f, "both would give a type the name `{name}`"),
      Self::ExpectedWord => f.write_str("expected a word"),
      Self::ExpectedValue => f.write_str("expected a value: a number, a string, a word or a path"),
      Self::UnexpectedToken => f.write_str("expected `,` after a word and its value"),
      Self::AttributeForm => f.write_str("`grost` takes words in parentheses: `#[grost(..)]`"),
      Self::TooDeep => f.write_str("the words nest too deeply"),
      Self::MisplacedAttribute => {
        f.write_str("`#[grost(..)]` stands on a type, a field or a variant")
      }
    }
  }
}

/// Names the handle sizes around a number that is none.
fn handle_size(size: i128, f: &mut fmt::Formatter<'_>) -> fmt::Result {
  use crate::field::{MAX_HANDLE, MIN_HANDLE, inline_capacity};

  write!(f, "`{size}` is not a handle size. ")?;
  let holds = |size: i128| inline_capacity(size).unwrap_or(0);
  if size < MIN_HANDLE {
    write!(f, "{MIN_HANDLE} holds {} bytes inline", holds(MIN_HANDLE))
  } else if size > MAX_HANDLE {
    write!(f, "{MAX_HANDLE} holds {} bytes inline", holds(MAX_HANDLE))
  } else {
    let below = size - size.rem_euclid(8);
    let above = below + 8;
    write!(
      f,
      "{below} holds {} bytes inline, and {above} holds {}",
      holds(below),
      holds(above)
    )
  }
}
