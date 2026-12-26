//! [`SharedMap`] against the standard maps, and what its copies share.

use super::*;
use std::collections::{BTreeMap, HashSet};

/// A small generator of numbers (xorshift).
struct Random(u64);

impl Random {
    fn next(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % below
    }
}

fn check<K: Ord, V>(link: &Link<K, V>) -> u8 {
    let Some(node) = link else {
        return 0;
    };
    let (l, r) = (check(&node.left), check(&node.right));
    assert!(l.abs_diff(r) <= 1, "balanced");
    assert_eq!(node.height, 1 + l.max(r), "measured");
    node.height
}

fn same(map: &SharedMap<u64, String>, model: &BTreeMap<u64, String>) {
    check(&map.root);
    assert_eq!(map.len(), model.len());
    assert!(map.iter().eq(model.iter()), "entries and their order");
}

/// Inserts, changes, removals and copies that go on apart: every copy, the old ones too, is its
/// standard map, entries, order and answers.
#[test]
fn every_copy_is_its_standard_map() {
    for seed in 1..60 {
        let mut r = Random(seed * 0x9E37_79B9);
        let mut copies: Vec<(SharedMap<u64, String>, BTreeMap<u64, String>)> =
            vec![Default::default()];
        for step in 0..400 {
            let at = r.next(copies.len() as u64) as usize;
            let key = r.next(90);
            match r.next(10) {
                0 if copies.len() < 12 => {
                    let copy = copies[at].clone();
                    copies.push(copy);
                }
                0..=4 => {
                    let v = format!("{step}");
                    let (map, model) = &mut copies[at];
                    assert_eq!(map.insert(key, v.clone()), model.insert(key, v));
                }
                5..=6 => {
                    let (map, model) = &mut copies[at];
                    map.update(key, |v| v.push('x'));
                    model.entry(key).or_default().push('x');
                }
                _ => {
                    let (map, model) = &mut copies[at];
                    assert_eq!(map.remove(&key), model.remove(&key).is_some());
                }
            }
            let (map, model) = &copies[at];
            assert_eq!(map.get(&key), model.get(&key));
        }
        for (map, model) in &copies {
            same(map, model);
            assert!((0..90).all(|k| map.get(&k) == model.get(&k)));
        }
    }
}

/// Names are iterated in the order of [`Name`] under [`ByOrd`], and every name is found again
/// under [`ByHash`].
#[test]
fn names_in_both_orders() {
    let mut r = Random(7);
    let mut by_ord: SharedSet<Name> = SharedSet::default();
    let mut by_hash: SharedSet<Name, ByHash> = SharedSet::default();
    let mut model = std::collections::BTreeSet::new();
    for _ in 0..2000 {
        let mut n = Name::anonymous();
        for _ in 0..r.next(4) {
            n = match r.next(5) {
                0 => Name::mk_num(&n, r.next(3)),
                _ => Name::mk_str(&n, &format!("a{}", r.next(9))),
            };
        }
        let new = model.insert(n.clone());
        assert_eq!(by_ord.insert(n.clone()), new);
        assert_eq!(by_hash.insert(n), new);
    }
    assert!(by_ord.iter().eq(model.iter()));
    assert_eq!(by_hash.len(), model.len());
    assert!(model.iter().all(|n| by_hash.contains(n)));
}

fn nodes<K, V>(link: &Link<K, V>, into: &mut HashSet<usize>) {
    if let Some(node) = link {
        into.insert(Arc::as_ptr(node) as usize);
        nodes(&node.left, into);
        nodes(&node.right, into);
    }
}

/// `n` insertions with a copy kept after each hold n · log n nodes, not n².
#[test]
fn kept_copies_share_their_nodes() {
    let mut map: SharedMap<u64, u64> = SharedMap::default();
    let mut kept = Vec::new();
    for i in 0..2_000 {
        map.insert(i * 7919 % 2_003, i);
        kept.push(map.clone());
    }
    let mut all = HashSet::new();
    kept.iter().for_each(|m| nodes(&m.root, &mut all));
    let entries: usize = kept.iter().map(SharedMap::len).sum();
    assert_eq!(entries, 2_001_000);
    assert!(all.len() < 2_000 * 16, "{} nodes", all.len());
}

/// A map no other copy holds is changed in place.
#[test]
fn an_only_copy_is_changed_in_place() {
    let mut map: SharedMap<u64, u64> = (0..1_000).map(|i| (i, i)).collect();
    let (mut before, mut after) = (HashSet::new(), HashSet::new());
    nodes(&map.root, &mut before);
    map.update(500, |v| *v += 1);
    map.insert(1_000, 0);
    nodes(&map.root, &mut after);
    assert_eq!(after.difference(&before).count(), 1, "the new node");
}
