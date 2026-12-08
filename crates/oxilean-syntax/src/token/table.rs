//! The token table (`Lean.Parser.TokenTable`, a `Lean.Data.Trie` keyed by the token text).

use crate::syntax::BytePos;
use std::fmt;
use std::sync::Arc;

/// A token of the token table (`Lean.Parser.Token`, a string): a keyword or symbol such as
/// `def`, `:=`, `⟨`. Shared, because the same text is stored in the table, in first-token sets,
/// in forbidden-token lists and in atoms.
pub type Token = Arc<str>;

#[derive(Clone, Default)]
struct TrieNode {
    /// The token that ends at this node, if any.
    value: Option<Token>,
    /// The children by next byte, sorted by byte.
    children: Vec<(u8, Arc<TrieNode>)>,
}

/// The set of tokens the token reader knows at one point of a file: a trie over the UTF-8 bytes
/// of the tokens (`Lean.Data.Trie`).
///
/// The table is **persistent**: `clone` is one reference-count increment and
/// [`TokenTable::insert`] copies only the nodes on the path of the new token, so every snapshot
/// of the environment, every scope level and every parser context can hold its own table. This
/// matters because the table is a value of the parser *context* that changes inside a command
/// (`open … in` and parsers taken from the syntax stack add tokens for the extent of a
/// sub-parse, see [`crate::parser::ParserContext`]).
///
/// What a token is and which atoms of a grammar enter the table are rules E1 and E2 of the
/// engine study; the table itself only stores and matches.
#[derive(Clone, Default)]
pub struct TokenTable {
    root: Arc<TrieNode>,
    len: usize,
}

impl TokenTable {
    /// `Trie.empty`.
    pub fn new() -> TokenTable {
        TokenTable::default()
    }

    /// The number of tokens.
    pub fn len(&self) -> usize {
        self.len
    }

    /// `true` when the table has no token.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn node_of(&self, key: &str) -> Option<&TrieNode> {
        let mut node: &TrieNode = &self.root;
        for b in key.bytes() {
            let index = node.children.binary_search_by_key(&b, |(c, _)| *c).ok()?;
            node = &node.children[index].1;
        }
        Some(node)
    }

    /// `Trie.find?`: the stored token equal to `token`.
    pub fn find(&self, token: &str) -> Option<&Token> {
        self.node_of(token)?.value.as_ref()
    }

    /// `true` when `token` is in the table.
    pub fn contains(&self, token: &str) -> bool {
        self.find(token).is_some()
    }

    /// `Trie.insert`, as `addTokenConfig` uses it: adds `token` if it is not there yet. Returns
    /// `true` when the table changed. (The empty token can be stored; rejecting it is the
    /// business of the code that registers tokens, as in Lean.)
    pub fn insert(&mut self, token: &str) -> bool {
        if self.contains(token) {
            return false;
        }
        let mut node = Arc::make_mut(&mut self.root);
        for b in token.bytes() {
            let index = match node.children.binary_search_by_key(&b, |(c, _)| *c) {
                Ok(index) => index,
                Err(index) => {
                    node.children
                        .insert(index, (b, Arc::new(TrieNode::default())));
                    index
                }
            };
            node = Arc::make_mut(&mut node.children[index].1);
        }
        node.value = Some(Arc::from(token));
        self.len += 1;
        true
    }

    /// Removes `token` (the counterpart of [`TokenTable::insert`] for a state from which an
    /// entry leaves; Lean gets the same table back by restoring an older state). Copies only the
    /// nodes on the token's path and drops nodes left without token or child, so the table
    /// equals one built without the token. Returns `true` when the table changed.
    pub fn remove(&mut self, token: &str) -> bool {
        fn go(node: &mut TrieNode, bytes: &[u8]) {
            let Some((first, rest)) = bytes.split_first() else {
                node.value = None;
                return;
            };
            let Ok(index) = node.children.binary_search_by_key(first, |(c, _)| *c) else {
                return;
            };
            let empty = {
                let child = Arc::make_mut(&mut node.children[index].1);
                go(child, rest);
                child.value.is_none() && child.children.is_empty()
            };
            if empty {
                node.children.remove(index);
            }
        }
        if !self.contains(token) {
            return false;
        }
        go(Arc::make_mut(&mut self.root), token.as_bytes());
        self.len -= 1;
        true
    }

    /// `Trie.matchPrefix s t i endByte`: the **longest** token that the text `input` has at byte
    /// position `pos`, looking no further than `end` (maximal munch, rule E1). `None` when no
    /// token starts there. Positions past the text are clipped.
    pub fn match_prefix(&self, input: &str, pos: BytePos, end: BytePos) -> Option<&Token> {
        let bytes = input.as_bytes();
        let end = end.byte_idx().min(bytes.len());
        let mut node: &TrieNode = &self.root;
        let mut best = node.value.as_ref();
        let mut i = pos.byte_idx();
        while i < end {
            match node.children.binary_search_by_key(&bytes[i], |(c, _)| *c) {
                Ok(index) => node = &node.children[index].1,
                Err(_) => break,
            }
            if node.value.is_some() {
                best = node.value.as_ref();
                if super::faults::active(super::faults::Fault::FirstMatch) {
                    return best;
                }
            }
            i += 1;
        }
        best
    }

    fn collect(node: &TrieNode, out: &mut Vec<Token>) {
        if let Some(token) = &node.value {
            out.push(token.clone());
        }
        for (_, child) in &node.children {
            TokenTable::collect(child, out);
        }
    }

    /// `Trie.values`: all tokens. Lean leaves the order unspecified; here it is the byte order
    /// of the tokens, so that listings are deterministic.
    pub fn values(&self) -> Vec<Token> {
        let mut out = Vec::with_capacity(self.len);
        TokenTable::collect(&self.root, &mut out);
        out
    }

    /// `Trie.findPrefix`: all tokens that start with `prefix`, in byte order.
    pub fn find_prefix(&self, prefix: &str) -> Vec<Token> {
        let mut out = Vec::new();
        if let Some(node) = self.node_of(prefix) {
            TokenTable::collect(node, &mut out);
        }
        out
    }

    /// `true` when both tables are the same object (a cheap sufficient test for equality, used
    /// to skip work when a context change did not change the table).
    pub fn ptr_eq(&self, other: &TokenTable) -> bool {
        Arc::ptr_eq(&self.root, &other.root)
    }
}

impl fmt::Debug for TokenTable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TokenTable({} tokens)", self.len)
    }
}

impl<'a> FromIterator<&'a str> for TokenTable {
    fn from_iter<I: IntoIterator<Item = &'a str>>(iter: I) -> TokenTable {
        let mut table = TokenTable::new();
        for token in iter {
            table.insert(token);
        }
        table
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(i: usize) -> BytePos {
        BytePos::new(i)
    }

    #[test]
    fn remove_gives_the_table_built_without_the_token() {
        let full: TokenTable = ["a", "ab", "abc", "b"].into_iter().collect();
        let snapshot = full.clone();
        let mut t = full;
        assert!(t.remove("ab"));
        assert!(!t.remove("ab"));
        assert!(t.remove("abc"));
        let expected: TokenTable = ["a", "b"].into_iter().collect();
        assert_eq!(t.values(), expected.values());
        assert_eq!(t.len(), 2);
        assert_eq!(
            t.match_prefix("abc", pos(0), pos(3)).map(|t| &**t),
            Some("a")
        );
        // The snapshot is untouched.
        assert_eq!(snapshot.len(), 4);
        assert!(snapshot.contains("abc"));
    }

    #[test]
    fn insert_find_and_len() {
        let mut table = TokenTable::new();
        assert!(table.is_empty());
        assert!(table.insert(":="));
        assert!(table.insert(":"));
        assert!(!table.insert(":="), "inserting twice changes nothing");
        assert!(table.insert("⟨"));
        assert_eq!(table.len(), 3);
        assert!(table.contains(":") && table.contains(":=") && table.contains("⟨"));
        assert!(!table.contains("=") && !table.contains("") && !table.contains(":=="));
        assert_eq!(table.find(":=").map(|t| &**t), Some(":="));
    }

    #[test]
    fn longest_match() {
        let table: TokenTable = ["<", "<|", "<|>", "fun", "⟨", "⟨⟩"].into_iter().collect();
        let longest = |input: &str, at: usize, end: usize| {
            table
                .match_prefix(input, pos(at), pos(end))
                .map(|t| t.to_string())
        };
        assert_eq!(longest("<|> x", 0, 5).as_deref(), Some("<|>"));
        assert_eq!(longest("<| x", 0, 4).as_deref(), Some("<|"));
        assert_eq!(longest("<x", 0, 2).as_deref(), Some("<"));
        assert_eq!(longest("x<|>", 1, 4).as_deref(), Some("<|>"));
        assert_eq!(longest("x", 0, 1), None);
        // The token must end at or before `end`.
        assert_eq!(longest("<|>", 0, 2).as_deref(), Some("<|"));
        assert_eq!(longest("<|>", 0, 0), None);
        // A prefix of a token that is not itself a token does not match.
        assert_eq!(longest("fu", 0, 2), None);
        assert_eq!(longest("funny", 0, 5).as_deref(), Some("fun"));
        // Multi-byte tokens are matched byte-wise.
        assert_eq!(longest("⟨⟩", 0, 6).as_deref(), Some("⟨⟩"));
        assert_eq!(longest("⟨a", 0, 4).as_deref(), Some("⟨"));
        // Positions past the text are clipped.
        assert_eq!(longest("<", 5, 9), None);
        assert_eq!(longest("<", 0, 99).as_deref(), Some("<"));
    }

    #[test]
    fn snapshots_are_independent() {
        let mut base: TokenTable = ["a", "ab"].into_iter().collect();
        let snapshot = base.clone();
        assert!(snapshot.ptr_eq(&base));
        assert!(base.insert("abc"));
        assert!(!snapshot.ptr_eq(&base));
        assert!(!snapshot.contains("abc") && base.contains("abc"));
        assert_eq!(snapshot.len(), 2);
        let mut other = snapshot.clone();
        other.insert("b");
        assert!(!snapshot.contains("b") && !base.contains("b"));
    }

    #[test]
    fn listings_are_in_byte_order() {
        let table: TokenTable = ["b", "ab", "a", "abc", "⟨"].into_iter().collect();
        let texts = |tokens: Vec<Token>| tokens.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        assert_eq!(texts(table.values()), ["a", "ab", "abc", "b", "⟨"]);
        assert_eq!(texts(table.find_prefix("ab")), ["ab", "abc"]);
        assert!(table.find_prefix("x").is_empty());
        assert_eq!(format!("{table:?}"), "TokenTable(5 tokens)");
    }
}
