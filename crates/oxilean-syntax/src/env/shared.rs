//! **Maps whose copies share what they have in common** (step S4w, cost C5).
//!
//! The tables of a file (its constants, their kinds, its namespaces, …) grow with every
//! command, and a copy of them is kept in many places: the driver keeps the state after every
//! command, an `open N (x)` whose result is computed when a reader asks for it keeps the tables
//! of the moment before the command, and so does an `export` whose targets are a set
//! (`env::context`, modules `deferred` and `targets`). A table behind one [`Arc`] that is copied
//! on write costs its whole size at every command after a kept copy: `n` commands cost n².
//!
//! [`SharedMap`] is a balanced search tree (AVL) with an [`Arc`] at every node: a clone is one
//! reference count, and a change copies the nodes on the path to the key that another copy
//! holds, at most `1.44 · log2(n)` and the few of a rotation; a node no other copy holds is
//! changed in place. So `n` commands cost n · log n.
//!
//! **What a reader sees is what the map it replaces showed.** Under [`ByOrd`] the iteration is in
//! the order of the keys, as that of a [`std::collections::BTreeMap`] is: summaries are written
//! in it, and the first hit of a search is named in a gap's text. [`ByHash`] replaces a
//! [`std::collections::HashMap`] of names, whose order nothing could read: its order is that of
//! [`Name::quick_cmp`], the same in every run.

use crate::name::Name;
use std::borrow::Borrow;
use std::cmp::Ordering;
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

/// The order of the keys of a [`SharedMap`].
pub(crate) trait KeyOrder<Q: ?Sized> {
    fn compare(a: &Q, b: &Q) -> Ordering;
}

/// The order of the key's type ([`Ord`]).
pub(crate) struct ByOrd;

impl<Q: Ord + ?Sized> KeyOrder<Q> for ByOrd {
    fn compare(a: &Q, b: &Q) -> Ordering {
        a.cmp(b)
    }
}

/// Names by their hash first ([`Name::quick_cmp`]).
pub(crate) struct ByHash;

impl KeyOrder<Name> for ByHash {
    fn compare(a: &Name, b: &Name) -> Ordering {
        a.quick_cmp(b)
    }
}

type Link<K, V> = Option<Arc<Node<K, V>>>;

#[derive(Clone)]
struct Node<K, V> {
    key: K,
    value: V,
    left: Link<K, V>,
    right: Link<K, V>,
    height: u8,
}

fn height<K, V>(link: &Link<K, V>) -> u8 {
    link.as_ref().map_or(0, |n| n.height)
}

impl<K, V> Node<K, V> {
    fn measure(&mut self) {
        self.height = 1 + height(&self.left).max(height(&self.right));
    }

    /// The height of the left side minus that of the right one.
    fn lean(&self) -> i16 {
        i16::from(height(&self.left)) - i16::from(height(&self.right))
    }
}

/// Moves the left child of `top` to its place (`left`) or the right one.
fn rotate<K: Clone, V: Clone>(top: &mut Arc<Node<K, V>>, left: bool) {
    let node = Arc::make_mut(top);
    let child = if left {
        node.left.take()
    } else {
        node.right.take()
    };
    let Some(mut child) = child else {
        return;
    };
    let up = Arc::make_mut(&mut child);
    if left {
        node.left = up.right.take();
    } else {
        node.right = up.left.take();
    }
    node.measure();
    std::mem::swap(top, &mut child);
    let up = Arc::make_mut(top);
    if left {
        up.right = Some(child);
    } else {
        up.left = Some(child);
    }
    up.measure();
}

/// Restores the balance at `top`, whose sides are balanced and differ by at most two.
fn balance<K: Clone, V: Clone>(top: &mut Arc<Node<K, V>>) {
    let node = Arc::make_mut(top);
    node.measure();
    let lean = node.lean();
    if lean > 1 {
        if let Some(l) = node.left.as_mut().filter(|l| l.lean() < 0) {
            rotate(l, false);
        }
        rotate(top, true);
    } else if lean < -1 {
        if let Some(r) = node.right.as_mut().filter(|r| r.lean() > 0) {
            rotate(r, true);
        }
        rotate(top, false);
    }
}

/// Inserts a key that the tree has not.
fn insert_new<K: Clone, V: Clone, O: KeyOrder<K>>(link: &mut Link<K, V>, key: K, value: V) {
    let Some(top) = link else {
        *link = Some(Arc::new(Node {
            key,
            value,
            left: None,
            right: None,
            height: 1,
        }));
        return;
    };
    let node = Arc::make_mut(top);
    let side = if O::compare(&key, &node.key).is_lt() {
        &mut node.left
    } else {
        &mut node.right
    };
    insert_new::<K, V, O>(side, key, value);
    balance(top);
}

/// Takes the first entry out.
fn take_first<K: Clone, V: Clone>(link: &mut Link<K, V>) -> Option<(K, V)> {
    let top = link.as_mut()?;
    if top.left.is_some() {
        let first = take_first(&mut Arc::make_mut(top).left);
        balance(top);
        return first;
    }
    let first = (top.key.clone(), top.value.clone());
    let rest = top.right.clone();
    *link = rest;
    Some(first)
}

/// Takes out a key that the tree has.
fn remove_held<K, V, Q, O>(link: &mut Link<K, V>, key: &Q)
where
    K: Clone + Borrow<Q>,
    V: Clone,
    Q: ?Sized,
    O: KeyOrder<Q>,
{
    let Some(top) = link else {
        return;
    };
    match O::compare(key, top.key.borrow()) {
        Ordering::Less => remove_held::<K, V, Q, O>(&mut Arc::make_mut(top).left, key),
        Ordering::Greater => remove_held::<K, V, Q, O>(&mut Arc::make_mut(top).right, key),
        Ordering::Equal => {
            let node = Arc::make_mut(top);
            match take_first(&mut node.right) {
                Some((k, v)) => {
                    node.key = k;
                    node.value = v;
                }
                None => {
                    let rest = node.left.take();
                    *link = rest;
                    return;
                }
            }
        }
    }
    balance(top);
}

/// **A map whose clones share their nodes** (the [module documentation](self)).
pub(crate) struct SharedMap<K, V, O = ByOrd> {
    root: Link<K, V>,
    len: usize,
    order: PhantomData<fn() -> O>,
}

impl<K, V, O> Clone for SharedMap<K, V, O> {
    fn clone(&self) -> Self {
        SharedMap {
            root: self.root.clone(),
            len: self.len,
            order: PhantomData,
        }
    }
}

impl<K, V, O> Default for SharedMap<K, V, O> {
    fn default() -> Self {
        SharedMap {
            root: None,
            len: 0,
            order: PhantomData,
        }
    }
}

impl<K: fmt::Debug, V: fmt::Debug, O> fmt::Debug for SharedMap<K, V, O> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<K: PartialEq, V: PartialEq, O> PartialEq for SharedMap<K, V, O> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().eq(other.iter())
    }
}

impl<K: Eq, V: Eq, O> Eq for SharedMap<K, V, O> {}

impl<K, V, O> SharedMap<K, V, O> {
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The entries in the order `O`.
    pub(crate) fn iter(&self) -> Iter<'_, K, V> {
        let mut out = Iter { above: Vec::new() };
        out.descend(&self.root);
        out
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &K> {
        self.iter().map(|(k, _)| k)
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, v)| v)
    }

    pub(crate) fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: ?Sized,
        O: KeyOrder<Q>,
    {
        let mut at = self.root.as_deref();
        while let Some(node) = at {
            at = match O::compare(key, node.key.borrow()) {
                Ordering::Less => node.left.as_deref(),
                Ordering::Greater => node.right.as_deref(),
                Ordering::Equal => return Some(&node.value),
            };
        }
        None
    }

    pub(crate) fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: ?Sized,
        O: KeyOrder<Q>,
    {
        self.get(key).is_some()
    }
}

impl<K: Clone, V: Clone, O: KeyOrder<K>> SharedMap<K, V, O> {
    /// The value of `key`, for a change.
    fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        // Nothing is copied for a key that is not there.
        self.get(key)?;
        let mut at = self.root.as_mut();
        while let Some(top) = at {
            let node = Arc::make_mut(top);
            at = match O::compare(key, &node.key) {
                Ordering::Less => node.left.as_mut(),
                Ordering::Greater => node.right.as_mut(),
                Ordering::Equal => return Some(&mut node.value),
            };
        }
        None
    }

    /// Sets the value of `key`; the one it had.
    pub(crate) fn insert(&mut self, key: K, value: V) -> Option<V> {
        if let Some(held) = self.get_mut(&key) {
            return Some(std::mem::replace(held, value));
        }
        insert_new::<K, V, O>(&mut self.root, key, value);
        self.len += 1;
        None
    }

    /// Changes the value of `key`, the default one where it has none.
    pub(crate) fn update(&mut self, key: K, change: impl FnOnce(&mut V))
    where
        V: Default,
    {
        if let Some(held) = self.get_mut(&key) {
            return change(held);
        }
        let mut value = V::default();
        change(&mut value);
        insert_new::<K, V, O>(&mut self.root, key, value);
        self.len += 1;
    }

    /// Takes `key` out; whether it was there.
    pub(crate) fn remove(&mut self, key: &K) -> bool {
        let held = self.contains_key(key);
        if held {
            remove_held::<K, V, K, O>(&mut self.root, key);
            self.len -= 1;
        }
        held
    }
}

impl<K: Clone, V: Clone, O: KeyOrder<K>> FromIterator<(K, V)> for SharedMap<K, V, O> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(entries: I) -> Self {
        let mut out = SharedMap::default();
        for (k, v) in entries {
            out.insert(k, v);
        }
        out
    }
}

/// The entries of a [`SharedMap`] in order.
pub(crate) struct Iter<'a, K, V> {
    /// The nodes whose left side is done, the next one last.
    above: Vec<&'a Node<K, V>>,
}

impl<'a, K, V> Iter<'a, K, V> {
    fn descend(&mut self, link: &'a Link<K, V>) {
        let mut at = link.as_deref();
        while let Some(node) = at {
            self.above.push(node);
            at = node.left.as_deref();
        }
    }
}

impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<Self::Item> {
        let node = self.above.pop()?;
        self.descend(&node.right);
        Some((&node.key, &node.value))
    }
}

/// **A set whose clones share their nodes** (the [module documentation](self)).
pub(crate) struct SharedSet<K, O = ByOrd>(SharedMap<K, (), O>);

impl<K, O> Clone for SharedSet<K, O> {
    fn clone(&self) -> Self {
        SharedSet(self.0.clone())
    }
}

impl<K, O> Default for SharedSet<K, O> {
    fn default() -> Self {
        SharedSet(SharedMap::default())
    }
}

impl<K: fmt::Debug, O> fmt::Debug for SharedSet<K, O> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

impl<K, O> SharedSet<K, O> {
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    /// The members in the order `O`.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &K> {
        self.0.keys()
    }

    pub(crate) fn contains<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: ?Sized,
        O: KeyOrder<Q>,
    {
        self.0.contains_key(key)
    }
}

impl<K: Clone, O: KeyOrder<K>> SharedSet<K, O> {
    /// Adds `key`; whether it is new.
    pub(crate) fn insert(&mut self, key: K) -> bool {
        self.0.insert(key, ()).is_none()
    }
}

#[cfg(test)]
#[path = "shared_tests.rs"]
mod shared_tests;
