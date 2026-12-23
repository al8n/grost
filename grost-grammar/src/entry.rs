//! Words as either program wrote them: a derive reads them from Rust tokens, and a schema compiler
//! builds them from a directive.

/// A value and where it was written. `S` is a program's own position: `proc_macro2::Span` for a
/// derive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spanned<T, S> {
  value: T,
  span: S,
}

impl<T, S> Spanned<T, S> {
  /// A value written at `span`.
  pub const fn new(value: T, span: S) -> Self {
    Self { value, span }
  }

  /// The value.
  pub const fn value(&self) -> &T {
    &self.value
  }

  /// Where it was written.
  pub const fn span(&self) -> &S {
    &self.span
  }
}

/// One word with what follows it.
#[derive(Debug, Clone)]
pub struct Entry<S> {
  word: Spanned<String, S>,
  value: Value<S>,
}

impl<S> Entry<S> {
  /// A word and what follows it.
  pub const fn new(word: Spanned<String, S>, value: Value<S>) -> Self {
    Self { word, value }
  }

  /// The word.
  pub const fn word(&self) -> &Spanned<String, S> {
    &self.word
  }

  /// What follows the word.
  pub const fn value(&self) -> &Value<S> {
    &self.value
  }
}

/// What follows a word.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Value<S> {
  /// Nothing: `stream`, or `stream: true`. A word with `false` or `null` says nothing, so there is
  /// no entry for it.
  Bare,
  /// `varint`, or `VARINT` in a schema. Always in lower case here: a schema compiler hands in
  /// `varint` for its own `VARINT`.
  Word(Spanned<String, S>),
  /// A number.
  Integer(Spanned<i128, S>),
  /// A string.
  Text(Spanned<String, S>),
  /// `as = crate::UnixMillis`. Only Rust writes one.
  Path(Spanned<syn::Path, S>),
  /// `reserved(3, 7)`, or `reserved: [3, 7]`.
  Integers(Vec<Spanned<i128, S>>),
  /// `implementors(User, Post)`.
  Paths(Vec<Spanned<syn::Path, S>>),
  /// `list(..)`, or `list: {..}`.
  Group(Vec<Entry<S>>),
}

/// How deeply words may nest. A field's type has a few layers.
pub(crate) const MAX_DEPTH: usize = 32;

/// A word that opens a group at [`MAX_DEPTH`] or deeper, where the words of `entries` have depth 0.
/// It keeps a list of what is still to visit: a caller's words can nest without end.
pub(crate) fn too_deep<S>(entries: &[Entry<S>]) -> Option<&Entry<S>> {
  let mut open: Vec<(&Entry<S>, usize)> = entries.iter().map(|entry| (entry, 0)).collect();
  while let Some((entry, depth)) = open.pop() {
    if let Value::Group(inner) = entry.value() {
      if depth >= MAX_DEPTH {
        return Some(entry);
      }
      open.extend(inner.iter().map(|inner| (inner, depth + 1)));
    }
  }
  None
}
