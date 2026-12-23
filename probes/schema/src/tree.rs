//! A generic message that contains itself, as a schema compiler writes it:
//! `type Tree<T> { value: T  kids: [Tree<T>!]!  next: Tree<T> }`. The compiler knows that `Tree<T>`
//! is a message, so the borrowed shapes name it, and a setter asks the new value what it left out.
//!
//! No impl names its own message in a `where` clause: that would be a cycle to the solver. Bounds
//! stand on the parameter alone.
use crate::Scope;
use core::{marker::PhantomData, mem};
use traits::{body_codec, grost::*, groto::*, groto_lazy::*, vec_lists};
use vitrina::Nullness;

#[derive(Clone, Debug, PartialEq)]
pub struct Tree<T: Nullness<Scope>> {
  pub value: T,
  pub kids: Vec<Tree<T>>,
  pub next: Option<Box<Tree<T>>>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct PartialTree<T: OwnedShape> {
  pub value: Option<T::PartialValue>,
  pub kids: Option<Vec<PartialTree<T>>>,
  pub next: Option<Box<PartialTree<T>>>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u32)]
pub enum TreeIndex {
  Value = 1,
  Kids = 2,
  Next = 3,
}
impl From<TreeIndex> for u32 {
  fn from(i: TreeIndex) -> u32 {
    i as u32
  }
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TreeSelector<S> {
  pub value: S,
  pub kids: Nested<TreeSelector<S>>,
  pub next: Nested<TreeSelector<S>>,
}
impl<S: Selector> Selector for TreeSelector<S> {
  const ALL: Self = Self {
    value: S::ALL,
    kids: Nested::ALL,
    next: Nested::ALL,
  };
  const NONE: Self = Self {
    value: S::NONE,
    kids: Nested::NONE,
    next: Nested::NONE,
  };
  fn is_all(&self) -> bool {
    self.value.is_all() && self.kids.is_all() && self.next.is_all()
  }
  fn is_none(&self) -> bool {
    self.value.is_none() && self.kids.is_none() && self.next.is_none()
  }
  fn is_subset_of(&self, wider: &Self) -> bool {
    self.value.is_subset_of(&wider.value)
      && self.kids.is_subset_of(&wider.kids)
      && self.next.is_subset_of(&wider.next)
  }
}
impl<S: Selector> TreeSelector<S> {
  pub fn contains(&self, field: TreeIndex) -> bool {
    match field {
      TreeIndex::Value => !self.value.is_none(),
      TreeIndex::Kids => !self.kids.is_none(),
      TreeIndex::Next => !self.next.is_none(),
    }
  }
}

impl<T: Nullness<Scope>> Nullness<Scope> for Tree<T> {
  type NonNull = Self;
}
impl<T: Arg<Scope>> Selectable for Tree<T> {
  type Selector = TreeSelector<T::Selector>;
  type Null = Never;
}
impl<T: OwnedArg<Scope>> OwnedShape for Tree<T> {
  type Partial = PartialTree<T>;
  type PartialValue = PartialTree<T>;
  fn absent() -> Option<Self> {
    None
  }
  fn into_partial(self) -> PartialTree<T> {
    PartialTree {
      value: self.value.into_partial_value(),
      kids: self.kids.into_partial_value(),
      next: self.next.into_partial_value(),
    }
  }
  fn into_partial_value(self) -> Option<PartialTree<T>> {
    Some(self.into_partial())
  }
  fn complete(p: PartialTree<T>) -> Result<Self, Incomplete> {
    Ok(Tree {
      value: match p.value {
        Some(v) => T::complete_value(v)?,
        None => T::absent().ok_or("Tree.value")?,
      },
      kids: <Vec<Tree<T>> as OwnedShape>::complete_value(p.kids.ok_or("Tree.kids")?)?,
      next: match p.next {
        Some(v) => <Option<Box<Tree<T>>> as OwnedShape>::complete_value(v)?,
        None => None,
      },
    })
  }
  fn complete_value(p: PartialTree<T>) -> Result<Self, Incomplete> {
    Self::complete(p)
  }
}
impl<T: Arg<Scope>> Message for Tree<T> {
  type Index = TreeIndex;
  const NAME: &'static str = "Tree";
  fn selects(sel: &Self::Selector, field: TreeIndex) -> bool {
    sel.contains(field)
  }
}
impl<T: OwnedShape> Keep<TreeSelector<T::Selector>> for PartialTree<T> {
  fn keep(&mut self, sel: &TreeSelector<T::Selector>) -> Result<(), Edited> {
    keep_field(&mut self.value, &sel.value)?;
    keep_field(&mut self.kids, &*sel.kids.get())?;
    keep_field(&mut self.next, &*sel.next.get())
  }
}

// --- the binary flavor
type Val<T> = <T as Encodable<Groto>>::Value;
type Sing<T> = <T as Encodable<Groto>>::Single;
type Obj<T> = ObjectMarker<Tree<T>>;
type Kids<T> = ListMarker<Obj<T>>;
type Sel<T> = TreeSelector<<T as Selectable>::Selector>;

fn field_of<T: EncodeParam<Scope, Groto>>(key: Key) -> Option<(TreeIndex, Form)> {
  match key.tag {
    1 => value_form::<T>(key).map(|form| (TreeIndex::Value, form)),
    2 => list_form::<Obj<T>>(key).map(|form| (TreeIndex::Kids, form)),
    3 => value_form::<Tree<T>>(key).map(|form| (TreeIndex::Next, form)),
    _ => None,
  }
}

/// What a shape holds, by reference. `N` is the same shape of a tree below.
struct Parts<'f, V, N> {
  value: Option<&'f V>,
  kids: Option<&'f Vec<N>>,
  next: Option<&'f Box<N>>,
}
/// The one encode. `value` is written under `VM`: `Single` in a full shape, and `Value` in a
/// partial one.
fn encode_fields<T, VM, V, N>(
  p: Parts<'_, V, N>,
  sel: Option<&Sel<T>>,
  b: &mut Vec<u8>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  T: EncodeParam<Scope, Groto>,
  VM: Wire<Groto, Selector = <T as Selectable>::Selector>,
  V: PartialEncode<Groto, VM>,
  N: PartialEncode<Groto, Obj<T>>,
{
  let kids = sel.map(|s| s.kids.get());
  let next = sel.map(|s| s.next.get());
  put_selected::<VM, V>(b, 1, p.value, sel.map(|s| &s.value), cx)?;
  put_selected::<Kids<T>, Vec<N>>(b, 2, p.kids, kids.as_deref(), cx)?;
  put_selected::<Obj<T>, Box<N>>(b, 3, p.next, next.as_deref(), cx)
}
fn forward_fields<T, VM, V, N>(
  p: Parts<'_, V, N>,
  b: &mut Vec<u8>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  T: EncodeParam<Scope, Groto>,
  VM: Wire<Groto>,
  V: Forward<Groto, VM>,
  N: Forward<Groto, Obj<T>>,
{
  put_field::<VM, V>(b, 1, p.value, &Forwarded, cx)?;
  put_field::<Kids<T>, Vec<N>>(b, 2, p.kids, &Forwarded, cx)?;
  put_field::<Obj<T>, Box<N>>(b, 3, p.next, &Forwarded, cx)
}
body_codec!([T: EncodeParam<Scope, Groto>] Tree<T>, Obj<T>, |s, sel, b, cx| {
  let p = Parts { value: Some(&s.value), kids: Some(&s.kids), next: s.next.as_ref() };
  encode_fields::<T, Sing<T>, T, Tree<T>>(p, sel, b, cx)
});
body_codec!([T: Param<Scope, Groto>] PartialTree<T>, Obj<T>, |s, sel, b, cx| {
  let p = Parts { value: s.value.as_ref(), kids: s.kids.as_ref(), next: s.next.as_ref() };
  encode_fields::<T, Val<T>, <T as OwnedShape>::PartialValue, PartialTree<T>>(p, sel, b, cx)
});
body_codec!(['a, T: Param<Scope, Groto> + 'a] TreeRef<'a, T>, Obj<T>, |s, sel, b, cx| {
  encode_fields::<T, Sing<T>, <T as Shape<Groto>>::Ref<'a>, TreeRef<'a, T>>(s.parts(), sel, b, cx)
});
body_codec!(['a, T: Param<Scope, Groto> + 'a] PartialTreeRef<'a, T>, Obj<T>, |s, sel, b, cx| {
  encode_fields::<T, Val<T>, <T as Shape<Groto>>::PartialRefValue<'a>, PartialTreeRef<'a, T>>(s.parts(), sel, b, cx)
});

// --- the owned decoders
impl<'de, T: Param<Scope, Groto>> Decode<'de, Groto, Obj<T>> for Tree<T> {
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let mut b = r.sub()?;
    let mut kids = Fill::<Vec<Tree<T>>>::default();
    let (mut value, mut next) = (None, None);
    loop {
      let start = b.pos();
      let Some(key) = b.key()? else { break };
      match field_of::<T>(key) {
        Some((TreeIndex::Value, form)) => {
          one_value(form)?;
          value = Some(<T as Decode<'de, Groto, Sing<T>>>::decode(&mut b, cx)?)
        }
        Some((TreeIndex::Kids, form)) => kids.record::<Obj<T>, Tree<T>>(
          (form, start, key.tag),
          &mut b,
          cx,
          |r, cx| <Vec<Tree<T>> as Decode<'de, Groto, Kids<T>>>::decode(r, cx),
          |r, cx| <Tree<T> as Decode<'de, Groto, Obj<T>>>::decode(r, cx),
          || None,
        )?,
        Some((TreeIndex::Next, form)) => {
          one_value(form)?;
          next = Some(<Box<Tree<T>> as Decode<'de, Groto, Obj<T>>>::decode(
            &mut b, cx,
          )?)
        }
        None => b.skip(key)?,
      }
    }
    Ok(Tree {
      value: match value {
        Some(v) => v,
        None => <T as OwnedShape>::absent().ok_or("Tree.value")?,
      },
      kids: kids.list.ok_or("Tree.kids")?,
      next,
    })
  }
}
impl<'de, T: Param<Scope, Groto>> PartialDecode<'de, Groto, Obj<T>> for PartialTree<T> {
  fn partial_decode(
    r: &mut Reader<'de>,
    sel: &Sel<T>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let mut b = r.sub()?;
    let (in_kids, in_next) = (sel.kids.get(), sel.next.get());
    let mut kids = Fill::<Vec<PartialTree<T>>>::default();
    let (mut value, mut next) = (None, None);
    loop {
      let start = b.pos();
      let Some(key) = b.key()? else { break };
      match field_of::<T>(key).filter(|(f, _)| sel.contains(*f)) {
        Some((TreeIndex::Value, form)) => {
          one_value(form)?;
          value = Some(<<T as OwnedShape>::PartialValue as PartialDecode<
            'de,
            Groto,
            Val<T>,
          >>::partial_decode(&mut b, &sel.value, cx)?)
        }
        Some((TreeIndex::Kids, form)) => kids.record::<Obj<T>, PartialTree<T>>(
          (form, start, key.tag),
          &mut b,
          cx,
          |r, cx| {
            <Vec<PartialTree<T>> as PartialDecode<'de, Groto, Kids<T>>>::partial_decode(
              r, &*in_kids, cx,
            )
          },
          |r, cx| {
            <PartialTree<T> as PartialDecode<'de, Groto, Obj<T>>>::partial_decode(r, &*in_kids, cx)
          },
          || None,
        )?,
        Some((TreeIndex::Next, form)) => {
          one_value(form)?;
          next = Some(<Box<PartialTree<T>> as PartialDecode<
            'de,
            Groto,
            Obj<T>,
          >>::partial_decode(&mut b, &*in_next, cx)?)
        }
        None => b.skip(key)?,
      }
    }
    Ok(PartialTree {
      value,
      kids: kids.list,
      next,
    })
  }
}

// --- the eager borrowed shapes
pub struct TreeRef<'a, T: Param<Scope, Groto> + 'a> {
  value: <T as Shape<Groto>>::Ref<'a>,
  kids: Vec<TreeRef<'a, T>>,
  next: Option<Box<TreeRef<'a, T>>>,
  meta: Meta<'a>,
}
pub struct PartialTreeRef<'a, T: Param<Scope, Groto> + 'a> {
  value: Option<<T as Shape<Groto>>::PartialRefValue<'a>>,
  kids: Option<Vec<PartialTreeRef<'a, T>>>,
  next: Option<Box<PartialTreeRef<'a, T>>>,
  /// The fields this shape holds, one bit each: a record of any other field is copied on forward.
  held: u8,
  meta: Meta<'a>,
}
const fn bit(f: TreeIndex) -> u8 {
  1 << (f as u8)
}
const FIELDS: [TreeIndex; 3] = [TreeIndex::Value, TreeIndex::Kids, TreeIndex::Next];

impl<'a, T: Param<Scope, Groto> + 'a> TreeRef<'a, T> {
  pub fn next_mut(&mut self) -> &mut Option<Box<TreeRef<'a, T>>> {
    self.meta.dirty = true;
    &mut self.next
  }
  fn parts(&self) -> Parts<'_, <T as Shape<Groto>>::Ref<'a>, TreeRef<'a, T>> {
    Parts {
      value: Some(&self.value),
      kids: Some(&self.kids),
      next: self.next.as_ref(),
    }
  }
}
impl<'a, T: Param<Scope, Groto> + 'a> PartialTreeRef<'a, T> {
  /// This field holds a message, so the new one says itself what it left out.
  pub fn set_next(&mut self, v: Option<Box<PartialTreeRef<'a, T>>>) {
    self
      .meta
      .set_message(v.as_ref().is_some_and(|v| v.meta.skipped()));
    self.held |= bit(TreeIndex::Next);
    self.next = v;
  }
  /// Nobody can say what is put in here.
  pub fn next_mut(&mut self) -> &mut Option<Box<PartialTreeRef<'a, T>>> {
    self.meta.set_message(true);
    self.held |= bit(TreeIndex::Next);
    &mut self.next
  }
  /// Checks what decoding skipped, here and below, and remembers that it passed.
  pub fn validate(&mut self, ctx: &Context) -> Result<(), EncodeError> {
    <Self as Forward<Groto, Obj<T>>>::check(self, ctx)?;
    self.meta.checked = true;
    Ok(())
  }
  fn parts(&self) -> Parts<'_, <T as Shape<Groto>>::PartialRefValue<'a>, PartialTreeRef<'a, T>> {
    Parts {
      value: self.value.as_ref(),
      kids: self.kids.as_ref(),
      next: self.next.as_ref(),
    }
  }
}
/// Reads each record whose field is not in `held`, by the field's own type, and keeps nothing. It
/// asks for the form of each value, at every depth. A field that is missing or that comes twice is
/// no matter here.
fn check_fields<T: Param<Scope, Groto>>(
  mut b: Reader<'_>,
  held: u8,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<(), DecodeError> {
  while let Some(key) = b.key()? {
    match field_of::<T>(key).filter(|(f, _)| held & bit(*f) == 0) {
      None => b.skip(key)?,
      Some((TreeIndex::Value, form)) => check_value::<T>(form, &mut b, cx)?,
      Some((TreeIndex::Kids, form)) => check_list::<Tree<T>>(form, &mut b, cx)?,
      Some((TreeIndex::Next, form)) => check_value::<Tree<T>>(form, &mut b, cx)?,
    }
  }
  Ok(())
}
impl<'a, T: Param<Scope, Groto> + 'a> Forward<Groto, Obj<T>> for TreeRef<'a, T> {
  fn forward_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    let mut b = Vec::new();
    let _ = <Self as Forward<Groto, Obj<T>>>::forward(
      self,
      &mut Out { buf: &mut b },
      &mut WriteCx { ctx: cx.ctx },
    );
    b.len()
  }
  fn forward(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    if !self.meta.dirty {
      put_body(out, self.meta.source);
      return Ok(());
    }
    let mut b = Vec::new();
    forward_fields::<T, Sing<T>, <T as Shape<Groto>>::Ref<'a>, TreeRef<'a, T>>(
      self.parts(),
      &mut b,
      cx,
    )?;
    if self.meta.unknown > 0 {
      for raw in undecoded(self.meta.source, |key| field_of::<T>(key).is_none()) {
        b.extend_from_slice(raw)
      }
    }
    put_body(out, &b);
    Ok(())
  }
}
impl<'a, T: Param<Scope, Groto> + 'a> Forward<Groto, Obj<T>> for PartialTreeRef<'a, T> {
  fn check(&self, ctx: &Context) -> Result<(), EncodeError> {
    if !self.meta.unchecked() {
      return Ok(());
    }
    #[cfg(test)]
    crate::tests::note_a_check();
    if self.meta.unselected {
      let mut cx = DecodeCx::<Groto>::new(ctx, usize::MAX);
      check_fields::<T>(Reader::new(self.meta.source), self.held, &mut cx)?
    }
    if self.meta.below {
      if let Some(v) = &self.value {
        <<T as Shape<Groto>>::PartialRefValue<'a> as Forward<Groto, Val<T>>>::check(v, ctx)?
      }
      if let Some(v) = &self.kids {
        <Vec<PartialTreeRef<'a, T>> as Forward<Groto, Kids<T>>>::check(v, ctx)?
      }
      if let Some(v) = &self.next {
        <Box<PartialTreeRef<'a, T>> as Forward<Groto, Obj<T>>>::check(v, ctx)?
      }
    }
    Ok(())
  }
  fn forward_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    let mut b = Vec::new();
    let _ = <Self as Forward<Groto, Obj<T>>>::forward(
      self,
      &mut Out { buf: &mut b },
      &mut WriteCx { ctx: cx.ctx },
    );
    b.len()
  }
  fn forward(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    if !self.meta.dirty {
      put_body(out, self.meta.source);
      return Ok(());
    }
    let mut b = Vec::new();
    forward_fields::<T, Val<T>, <T as Shape<Groto>>::PartialRefValue<'a>, PartialTreeRef<'a, T>>(
      self.parts(),
      &mut b,
      cx,
    )?;
    if self.meta.unselected || self.meta.unknown > 0 {
      let mine = |key| field_of::<T>(key).is_some_and(|(f, _)| self.held & bit(f) != 0);
      for raw in undecoded(self.meta.source, |key| !mine(key)) {
        b.extend_from_slice(raw)
      }
    }
    put_body(out, &b);
    Ok(())
  }
}
impl<'a, T: Param<Scope, Groto> + 'a> IntoOwnedShape<Groto, Tree<T>> for TreeRef<'a, T> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Tree<T>, DecodeError> {
    type Next<X> = Option<Box<X>>;
    Ok(Tree {
      value: <<T as Shape<Groto>>::Ref<'a> as IntoOwnedShape<Groto, T>>::to_owned_shape(
        &self.value,
        cx,
      )?,
      kids: <Vec<TreeRef<'a, T>> as IntoOwnedShape<Groto, Vec<Tree<T>>>>::to_owned_shape(
        &self.kids, cx,
      )?,
      next: <Next<TreeRef<'a, T>> as IntoOwnedShape<Groto, Next<Tree<T>>>>::to_owned_shape(
        &self.next, cx,
      )?,
    })
  }
}
impl<'a, T: Param<Scope, Groto> + 'a> IntoOwnedShape<Groto, PartialTree<T>>
  for PartialTreeRef<'a, T>
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<PartialTree<T>, DecodeError> {
    type Below<'x, X> = PartialTreeRef<'x, X>;
    let value = match &self.value {
      Some(v) => Some(
        <<T as Shape<Groto>>::PartialRefValue<'a> as IntoOwnedShape<
          Groto,
          <T as OwnedShape>::PartialValue,
        >>::to_owned_shape(v, cx)?,
      ),
      None => None,
    };
    let kids = match &self.kids {
      Some(v) => Some(<Vec<Below<'a, T>> as IntoOwnedShape<
        Groto,
        Vec<PartialTree<T>>,
      >>::to_owned_shape(v, cx)?),
      None => None,
    };
    let next = match &self.next {
      Some(v) => Some(<Box<Below<'a, T>> as IntoOwnedShape<
        Groto,
        Box<PartialTree<T>>,
      >>::to_owned_shape(v, cx)?),
      None => None,
    };
    Ok(PartialTree { value, kids, next })
  }
}
impl<'a, T: Param<Scope, Groto> + 'a> Keep<Sel<T>> for PartialTreeRef<'a, T> {
  fn keep(&mut self, sel: &Sel<T>) -> Result<(), Edited> {
    if self.meta.dirty {
      return Err(Edited);
    }
    keep_field(&mut self.value, &sel.value)?;
    keep_field(&mut self.kids, &*sel.kids.get())?;
    keep_field(&mut self.next, &*sel.next.get())?;
    let kept = FIELDS
      .into_iter()
      .filter(|f| sel.contains(*f))
      .fold(0, |b, f| b | bit(f));
    self.meta.unselected |= self.held & !kept != 0;
    self.held &= kept;
    let whole = |f: TreeIndex| match f {
      TreeIndex::Value => sel.value.is_all(),
      TreeIndex::Kids => sel.kids.is_all(),
      TreeIndex::Next => sel.next.is_all(),
    };
    self.meta.below |= FIELDS
      .into_iter()
      .any(|f| self.held & bit(f) != 0 && !whole(f));
    Ok(())
  }
}

// --- the lazy shapes
pub struct LazyTreeRef<RB, T> {
  at: Handle<RB, 3>,
  _t: PhantomData<fn() -> T>,
}
pub struct LazyPartialTreeRef<RB, T: Selectable> {
  at: Handle<RB, 3>,
  sel: TreeSelector<T::Selector>,
}
impl<RB: Chunk, T: Param<Scope, Groto>> LazyTreeRef<RB, T> {
  fn new(body: RB, cx: &DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    Ok(Self {
      at: Handle::new(body, cx, |key| field_of::<T>(key).map(|(_, form)| form))?,
      _t: PhantomData,
    })
  }
  pub fn value(&self) -> Result<Option<<T as Shape<Groto>>::Lazy<RB>>, DecodeError> {
    self.at.value::<T>(1)
  }
  pub fn kids(&self) -> Result<LazyList<RB, Tree<T>>, DecodeError> {
    self.at.list::<Tree<T>>(2)
  }
  pub fn next(&self) -> Result<Option<LazyTreeRef<RB, T>>, DecodeError> {
    self.at.value::<Tree<T>>(3)
  }
}
impl<RB: Chunk, T: Param<Scope, Groto>> LazyPartialTreeRef<RB, T> {
  fn new(body: RB, sel: Sel<T>, cx: &DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    Ok(Self {
      at: Handle::new(body, cx, |key| field_of::<T>(key).map(|(_, form)| form))?,
      sel,
    })
  }
  pub fn kids(&self) -> Result<Option<LazyPartialList<RB, Tree<T>>>, DecodeError> {
    self.at.partial_list::<Tree<T>>(2, &*self.sel.kids.get())
  }
  pub fn next(&self) -> Result<Option<LazyPartialTreeRef<RB, T>>, DecodeError> {
    self.at.partial_value::<Tree<T>>(3, &*self.sel.next.get())
  }
}
impl<RB: Chunk, T: Param<Scope, Groto>> LazyShape<Groto, Tree<T>> for LazyTreeRef<RB, T> {
  fn validate(&mut self, cx: &mut DecodeCx<'_, Groto>) -> Result<(), DecodeError> {
    check_fields::<T>(self.at.reader(), 0, cx)
  }
  fn to_eager<'a>(&'a self, cx: &mut DecodeCx<'_, Groto>) -> Result<TreeRef<'a, T>, DecodeError>
  where
    Tree<T>: 'a,
  {
    read_ref::<T>(self.at.reader(), cx)
  }
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Tree<T>, DecodeError> {
    let r = read_ref::<T>(self.at.reader(), cx)?;
    <TreeRef<'_, T> as IntoOwnedShape<Groto, Tree<T>>>::to_owned_shape(&r, cx)
  }
}
impl<RB: Chunk, T: Param<Scope, Groto>> LazyPartialShape<Groto, Tree<T>>
  for LazyPartialTreeRef<RB, T>
{
  fn validate(&mut self, cx: &mut DecodeCx<'_, Groto>) -> Result<(), DecodeError> {
    check_fields::<T>(self.at.reader(), 0, cx)
  }
  fn to_eager<'a>(
    &'a self,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PartialTreeRef<'a, T>, DecodeError>
  where
    Tree<T>: 'a,
  {
    read_partial_ref::<T>(self.at.reader(), &self.sel, cx)
  }
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<PartialTree<T>, DecodeError> {
    let r = read_partial_ref::<T>(self.at.reader(), &self.sel, cx)?;
    <PartialTreeRef<'_, T> as IntoOwnedShape<Groto, PartialTree<T>>>::to_owned_shape(&r, cx)
  }
}

// --- the borrowed decoders, and the family
fn read_ref<'a, T: Param<Scope, Groto> + 'a>(
  mut b: Reader<'a>,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<TreeRef<'a, T>, DecodeError> {
  let mut kids = Fill::<Vec<TreeRef<'a, T>>>::default();
  let (mut value, mut next, mut unknown) = (None, None, 0);
  loop {
    let start = b.pos();
    let Some(key) = b.key()? else { break };
    match field_of::<T>(key) {
      Some((TreeIndex::Value, form)) => {
        one_value(form)?;
        value = Some(<T as Shape<Groto>>::decode_ref(&mut b, cx)?)
      }
      Some((TreeIndex::Kids, form)) => kids.record::<Obj<T>, TreeRef<'a, T>>(
        (form, start, key.tag),
        &mut b,
        cx,
        |r, cx| <Vec<Tree<T>> as Shape<Groto>>::decode_ref(r, cx),
        |r, cx| <Tree<T> as Shape<Groto>>::decode_ref(r, cx),
        || None,
      )?,
      Some((TreeIndex::Next, form)) => {
        one_value(form)?;
        next = Some(<Box<Tree<T>> as Shape<Groto>>::decode_ref(&mut b, cx)?)
      }
      None => {
        b.skip(key)?;
        unknown += 1
      }
    }
  }
  Ok(TreeRef {
    value: match value {
      Some(v) => v,
      None => <T as Shape<Groto>>::absent_ref().ok_or("Tree.value")?,
    },
    kids: kids.list.ok_or("Tree.kids")?,
    next,
    meta: Meta::new(b.since(0), unknown, false, false),
  })
}
fn read_partial_ref<'a, T: Param<Scope, Groto> + 'a>(
  mut b: Reader<'a>,
  sel: &Sel<T>,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<PartialTreeRef<'a, T>, DecodeError> {
  let (in_kids, in_next) = (sel.kids.get(), sel.next.get());
  let mut kids = Fill::<Vec<PartialTreeRef<'a, T>>>::default();
  let (mut value, mut next, mut unknown, mut unselected) = (None, None, 0, false);
  let before = mem::take(&mut cx.skipped);
  loop {
    let start = b.pos();
    let Some(key) = b.key()? else { break };
    let field = field_of::<T>(key);
    match field.filter(|(f, _)| sel.contains(*f)) {
      Some((TreeIndex::Value, form)) => {
        one_value(form)?;
        value = Some(<T as Shape<Groto>>::decode_partial_ref(
          &mut b, &sel.value, cx,
        )?)
      }
      Some((TreeIndex::Kids, form)) => kids.record::<Obj<T>, PartialTreeRef<'a, T>>(
        (form, start, key.tag),
        &mut b,
        cx,
        |r, cx| <Vec<Tree<T>> as Shape<Groto>>::decode_partial_ref(r, &*in_kids, cx),
        |r, cx| <Tree<T> as Shape<Groto>>::decode_partial_ref_single(r, &*in_kids, cx),
        || None,
      )?,
      Some((TreeIndex::Next, form)) => {
        one_value(form)?;
        next = Some(<Box<Tree<T>> as Shape<Groto>>::decode_partial_ref(
          &mut b, &*in_next, cx,
        )?)
      }
      None => {
        b.skip(key)?;
        if field.is_some() {
          unselected = true
        } else {
          unknown += 1
        }
      }
    }
  }
  let below = cx.skipped;
  cx.skipped = before | unselected | below;
  let held = FIELDS
    .into_iter()
    .filter(|f| sel.contains(*f))
    .fold(0, |b, f| b | bit(f));
  Ok(PartialTreeRef {
    value,
    kids: kids.list,
    next,
    held,
    meta: Meta::new(b.since(0), unknown, unselected, below),
  })
}
impl<T: EncodeParam<Scope, Groto>> Encodable<Groto> for Tree<T> {
  type Value = Obj<T>;
  type Single = Obj<T>;
  type Element = Obj<T>;
  const STREAM_ELEMENT: Option<WireType> = None;
}
impl<T: Param<Scope, Groto>> Shape<Groto> for Tree<T> {
  fn check_form(
    r: &mut Reader<'_>,
    _: Place,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<(), DecodeError> {
    check_fields::<T>(r.sub()?, 0, cx)
  }
  type Ref<'a>
    = TreeRef<'a, T>
  where
    Self: 'a;
  type PartialRef<'a>
    = PartialTreeRef<'a, T>
  where
    Self: 'a;
  type PartialRefValue<'a>
    = PartialTreeRef<'a, T>
  where
    Self: 'a;
  vec_lists!();
  type Lazy<RB: Chunk> = LazyTreeRef<RB, T>;
  type LazyPartial<RB: Chunk> = LazyPartialTreeRef<RB, T>;
  fn absent_ref<'a>() -> Option<TreeRef<'a, T>>
  where
    Self: 'a,
  {
    None
  }
  fn absent_partial_ref<'a>() -> Option<PartialTreeRef<'a, T>>
  where
    Self: 'a,
  {
    None
  }
  fn decode_ref<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<TreeRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_ref::<T>(r.sub()?, cx)
  }
  fn decode_ref_element<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<TreeRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_ref::<T>(r.sub()?, cx)
  }
  fn decode_partial_ref<'a>(
    r: &mut Reader<'a>,
    sel: &Sel<T>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PartialTreeRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_partial_ref::<T>(r.sub()?, sel, cx)
  }
  fn decode_partial_ref_single<'a>(
    r: &mut Reader<'a>,
    sel: &Sel<T>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PartialTreeRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_partial_ref::<T>(r.sub()?, sel, cx)
  }
  fn decode_partial_ref_element<'a>(
    r: &mut Reader<'a>,
    sel: &Sel<T>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PartialTreeRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_partial_ref::<T>(r.sub()?, sel, cx)
  }
  fn lazy<RB: Chunk>(
    bytes: RB,
    _: Place,
    cx: &DecodeCx<'_, Groto>,
  ) -> Result<LazyTreeRef<RB, T>, DecodeError> {
    LazyTreeRef::new(body_of(bytes), cx)
  }
  fn lazy_partial<RB: Chunk>(
    bytes: RB,
    _: Place,
    sel: Sel<T>,
    cx: &DecodeCx<'_, Groto>,
  ) -> Result<LazyPartialTreeRef<RB, T>, DecodeError> {
    LazyPartialTreeRef::new(body_of(bytes), sel, cx)
  }
}
pub fn decode<'a, T: Param<Scope, Groto> + 'a>(
  body: &'a [u8],
  ctx: &Context,
) -> Result<TreeRef<'a, T>, DecodeError> {
  read_ref::<T>(Reader::new(body), &mut DecodeCx::new(ctx, 1 << 20))
}
pub fn partial_decode<'a, T: Param<Scope, Groto> + 'a>(
  body: &'a [u8],
  sel: &Sel<T>,
  ctx: &Context,
) -> Result<PartialTreeRef<'a, T>, DecodeError> {
  read_partial_ref::<T>(Reader::new(body), sel, &mut DecodeCx::new(ctx, 1 << 20))
}
