//! Gate G-HASH-PRIM (wave E1, step S3; decision K1.h): the kernel's ports of Lean's hash
//! functions (`oxilean_kernel::lean_hash`, the `Name` and `Level` cells) reproduce every row of
//! Lean's own hash vectors (`librarydump hash-vectors`, `tools/lean-library-dump/RECORDS.md`
//! section 7) of the kinds `name`, `string`, `level`, `mix32`, `mix64`, `nat`, `list_nat` and
//! `literal_nat`; and gate G-HASH-IDS: the id hashes (`hash (FVarId.mk n)`, ...) reproduce the
//! rows of the id probe (`elab-core/gate/hash/ids/`), when that file is given.
//!
//! Ignored by default (it reads corpus files). Run:
//!
//! ```text
//! OXILEAN_HASH_VECTORS=<vectors.run1.tsv> [OXILEAN_HASH_ID_VECTORS=<ids tsv>] \
//!   cargo test -p oxilean-kernel --release --test lean_hash_vectors -- --ignored --nocapture
//! ```
//!
//! Every row of a gated kind must parse and be equal; a row that does not parse counts as a
//! failure. The expected row counts are those of the pinned vector file (E0 gate G-2:
//! `cut -f1 vectors.run1.tsv | sort | uniq -c`), written in the design before the first run.

use std::collections::BTreeMap;

use oxilean_kernel::bignat::BigNat;
use oxilean_kernel::lean_hash::{
    id_hash, list_hash, mix_hash, mix_hash32, name_hash_of_components, nat_hash, nat_literal_hash,
    string_hash, NameComponentRef,
};
use oxilean_kernel::{Level, Name};

/// The row counts of the gated kinds in `vectors.run1.tsv` (decision K1.h, G-HASH-PRIM).
const EXPECTED_ROWS: [(&str, usize); 8] = [
    ("name", 122_337),
    ("string", 33_291),
    ("level", 54),
    ("mix32", 2_064),
    ("mix64", 2_064),
    ("nat", 424),
    ("list_nat", 20),
    ("literal_nat", 424),
];

// ---------------------------------------------------------------------------------------------
// A small JSON reader: the vector inputs are JSON texts (`Json.compress`): strings, arrays,
// non-negative integers (up to and above 2^64), `null`.

#[derive(Debug, Clone)]
enum Json {
    Str(String),
    /// A non-negative integer, kept as its decimal text (values above 2^64 occur).
    Num(String),
    Arr(Vec<Json>),
    Null,
}

struct JsonParser<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> JsonParser<'a> {
    fn parse(text: &'a str) -> Result<Json, String> {
        let mut p = JsonParser {
            s: text.as_bytes(),
            i: 0,
        };
        let v = p.value()?;
        if p.i != p.s.len() {
            return Err(format!("trailing text at {}", p.i));
        }
        Ok(v)
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn value(&mut self) -> Result<Json, String> {
        match self.peek() {
            Some(b'"') => self.string().map(Json::Str),
            Some(b'[') => {
                self.i += 1;
                let mut items = Vec::new();
                if self.peek() == Some(b']') {
                    self.i += 1;
                    return Ok(Json::Arr(items));
                }
                loop {
                    items.push(self.value()?);
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Json::Arr(items));
                        }
                        other => return Err(format!("bad array at {}: {:?}", self.i, other)),
                    }
                }
            }
            Some(b'n') if self.s[self.i..].starts_with(b"null") => {
                self.i += 4;
                Ok(Json::Null)
            }
            Some(c) if c.is_ascii_digit() => {
                let start = self.i;
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.i += 1;
                }
                let text =
                    std::str::from_utf8(&self.s[start..self.i]).map_err(|e| e.to_string())?;
                Ok(Json::Num(text.to_string()))
            }
            other => Err(format!("unexpected {:?} at {}", other, self.i)),
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let h = self
            .s
            .get(self.i..self.i + 4)
            .ok_or_else(|| "short \\u escape".to_string())?;
        self.i += 4;
        let h = std::str::from_utf8(h).map_err(|e| e.to_string())?;
        u32::from_str_radix(h, 16).map_err(|e| e.to_string())
    }

    fn string(&mut self) -> Result<String, String> {
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = self
                .peek()
                .ok_or_else(|| "unterminated string".to_string())?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).map_err(|e| e.to_string()),
                b'\\' => {
                    let e = self.peek().ok_or_else(|| "bad escape".to_string())?;
                    self.i += 1;
                    let ch = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let hi = self.hex4()?;
                            let code = if (0xd800..0xdc00).contains(&hi) {
                                if self.s.get(self.i..self.i + 2) != Some(b"\\u") {
                                    return Err("lone high surrogate".to_string());
                                }
                                self.i += 2;
                                let lo = self.hex4()?;
                                if !(0xdc00..0xe000).contains(&lo) {
                                    return Err("bad low surrogate".to_string());
                                }
                                0x10000 + ((hi - 0xd800) << 10) + (lo - 0xdc00)
                            } else {
                                hi
                            };
                            char::from_u32(code).ok_or_else(|| format!("bad code point {code}"))?
                        }
                        other => return Err(format!("bad escape {other}")),
                    };
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                }
                other => out.push(other),
            }
        }
    }
}

fn json_u64(j: &Json) -> Result<u64, String> {
    match j {
        Json::Num(t) => t.parse::<u64>().map_err(|e| format!("{t}: {e}")),
        other => Err(format!("not a number: {other:?}")),
    }
}

fn json_str(j: &Json) -> Result<&str, String> {
    match j {
        Json::Str(s) => Ok(s),
        other => Err(format!("not a string: {other:?}")),
    }
}

fn json_arr(j: &Json) -> Result<&[Json], String> {
    match j {
        Json::Arr(a) => Ok(a),
        other => Err(format!("not an array: {other:?}")),
    }
}

fn bignat(text: &str) -> Result<BigNat, String> {
    BigNat::from_decimal_str(text).ok_or_else(|| format!("not a decimal: {text}"))
}

/// A `nameKey` (RECORDS.md: the JSON array of the name's components, a string or a number each)
/// as a kernel `Name`, built component by component (never through `Name::from_str`, which would
/// read a string component `"123"` as a number).
fn name_of_key(key: &str) -> Result<Name, String> {
    let comps = JsonParser::parse(key)?;
    let mut name = Name::anonymous();
    for c in json_arr(&comps)? {
        name = match c {
            Json::Str(s) => Name::mk_str(name, s.as_str()),
            Json::Num(_) => Name::mk_num(name, json_u64(c)?),
            other => return Err(format!("bad name component {other:?}")),
        };
    }
    Ok(name)
}

/// Lean's `toString` of a generated level (`Lean/Level.lean` `Level.format`): numerals,
/// parameters, `l + n`, `max a b`, `imax a b`, parentheses.
struct LevelParser {
    toks: Vec<String>,
    i: usize,
}

impl LevelParser {
    fn parse(text: &str) -> Result<Level, String> {
        let spaced = text.replace('(', " ( ").replace(')', " ) ");
        let toks = spaced.split_whitespace().map(str::to_string).collect();
        let mut p = LevelParser { toks, i: 0 };
        let l = p.expr()?;
        if p.i != p.toks.len() {
            return Err(format!("trailing level tokens in {text}"));
        }
        Ok(l)
    }

    fn peek(&self) -> Option<&str> {
        self.toks.get(self.i).map(String::as_str)
    }

    fn next(&mut self) -> Result<String, String> {
        let t = self
            .toks
            .get(self.i)
            .cloned()
            .ok_or_else(|| "level ends early".to_string())?;
        self.i += 1;
        Ok(t)
    }

    fn expr(&mut self) -> Result<Level, String> {
        let mut l = match self.peek() {
            Some("max") => {
                self.i += 1;
                let a = self.atom()?;
                let b = self.atom()?;
                Level::max(a, b)
            }
            Some("imax") => {
                self.i += 1;
                let a = self.atom()?;
                let b = self.atom()?;
                Level::imax(a, b)
            }
            _ => self.atom()?,
        };
        if self.peek() == Some("+") {
            self.i += 1;
            let n: u32 = self
                .next()?
                .parse()
                .map_err(|e| format!("level offset: {e}"))?;
            for _ in 0..n {
                l = Level::succ(l);
            }
        }
        Ok(l)
    }

    fn atom(&mut self) -> Result<Level, String> {
        let t = self.next()?;
        if t == "(" {
            let l = self.expr()?;
            if self.next()? != ")" {
                return Err("missing )".to_string());
            }
            return Ok(l);
        }
        if let Ok(n) = t.parse::<u32>() {
            return Ok(Level::from_nat(n));
        }
        Ok(Level::param(Name::str(t.as_str())))
    }
}

/// `Name.hash` of a `nameKey`: through the kernel's `Name` cell when every numeric component fits
/// a `u64` (and then also through the component function, which must agree), else through the
/// component function alone (`Name.hash`'s rule for `v ≥ 2^64`, which a kernel `Name` cannot
/// hold: counted as `wide` in the report).
fn name_key_hash(key: &str, wide: &mut usize) -> Result<u64, String> {
    let comps = JsonParser::parse(key)?;
    let comps = json_arr(&comps)?;
    let mut nums: Vec<BigNat> = Vec::new();
    for c in comps {
        if let Json::Num(t) = c {
            nums.push(bignat(t)?);
        }
    }
    let mut num_iter = nums.iter();
    let mut refs: Vec<NameComponentRef<'_>> = Vec::new();
    for c in comps {
        refs.push(match c {
            Json::Str(s) => NameComponentRef::Str(s),
            Json::Num(_) => NameComponentRef::Num(num_iter.next().ok_or("component count")?),
            other => return Err(format!("bad name component {other:?}")),
        });
    }
    let by_components = name_hash_of_components(refs);
    if nums.iter().all(|n| n.to_u64().is_some()) {
        let cell = name_of_key(key)?.lean_hash();
        if cell != by_components {
            return Err(format!(
                "cell {cell} differs from the component function {by_components}"
            ));
        }
    } else {
        *wide += 1;
    }
    Ok(by_components)
}

/// The kernel's value for one row of a gated kind; `Ok(None)` for a kind this gate does not cover.
fn port_value(kind: &str, input: &Json, wide: &mut usize) -> Result<Option<u64>, String> {
    let v = match kind {
        "name" => name_key_hash(json_str(input)?, wide)?,
        "string" => string_hash(json_str(input)?),
        "level" => u64::from(LevelParser::parse(json_str(input)?)?.lean_hash()),
        "mix64" => {
            let a = json_arr(input)?;
            mix_hash(json_u64(&a[0])?, json_u64(&a[1])?)
        }
        "mix32" => {
            let a = json_arr(input)?;
            let x = u32::try_from(json_u64(&a[0])?).map_err(|e| e.to_string())?;
            let y = u32::try_from(json_u64(&a[1])?).map_err(|e| e.to_string())?;
            u64::from(mix_hash32(x, y))
        }
        "nat" => nat_hash(&bignat(json_str(input)?)?),
        "literal_nat" => nat_literal_hash(&bignat(json_str(input)?)?),
        "list_nat" => {
            let mut hs = Vec::new();
            for x in json_arr(input)? {
                let Json::Num(t) = x else {
                    return Err("list element".to_string());
                };
                hs.push(nat_hash(&bignat(t)?));
            }
            list_hash(hs)
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}

#[derive(Default, Debug)]
struct KindCount {
    rows: usize,
    equal: usize,
    unequal: usize,
    unparsed: usize,
}

fn read_rows(path: &str) -> Vec<(String, String, String)> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => panic!("cannot read {path}: {e}"),
    };
    text.lines()
        .filter(|l| !l.is_empty())
        .map(|line| {
            let mut parts = line.splitn(3, '\t');
            let kind = parts.next().unwrap_or("").to_string();
            let input = parts.next().unwrap_or("").to_string();
            let value = parts.next().unwrap_or("").to_string();
            (kind, input, value)
        })
        .collect()
}

#[test]
#[ignore = "reads the hash vectors of the corpus (OXILEAN_HASH_VECTORS)"]
fn g_hash_prim() {
    let path = match std::env::var("OXILEAN_HASH_VECTORS") {
        Ok(p) => p,
        Err(_) => panic!("set OXILEAN_HASH_VECTORS to vectors.run1.tsv"),
    };
    let mut counts: BTreeMap<String, KindCount> = BTreeMap::new();
    let mut examples: Vec<String> = Vec::new();
    let mut wide = 0usize;
    for (kind, input, value) in read_rows(&path) {
        if !EXPECTED_ROWS.iter().any(|(k, _)| *k == kind) {
            continue;
        }
        let c = counts.entry(kind.clone()).or_default();
        c.rows += 1;
        let got = JsonParser::parse(&input).and_then(|j| port_value(&kind, &j, &mut wide));
        let want = value.parse::<u64>();
        match (got, want) {
            (Ok(Some(g)), Ok(w)) if g == w => c.equal += 1,
            (Ok(Some(g)), Ok(w)) => {
                c.unequal += 1;
                if examples.len() < 10 {
                    examples.push(format!("UNEQUAL {kind} {input} lean={w} port={g}"));
                }
            }
            (got, want) => {
                c.unparsed += 1;
                if examples.len() < 10 {
                    examples.push(format!("UNPARSED {kind} {input}: {got:?} {want:?}"));
                }
            }
        }
    }
    for (kind, c) in &counts {
        println!(
            "G-HASH-PRIM\t{kind}\trows={}\tequal={}\tunequal={}\tunparsed={}",
            c.rows, c.equal, c.unequal, c.unparsed
        );
    }
    println!("G-HASH-PRIM\tname rows with a numeric component >= 2^64 (component function only, no kernel Name): {wide}");
    for e in &examples {
        println!("{e}");
    }
    let mut ok = true;
    for (kind, expected) in EXPECTED_ROWS {
        let c = counts.get(kind);
        let (rows, equal) = c.map_or((0, 0), |c| (c.rows, c.equal));
        if rows != expected || equal != expected {
            println!("G-HASH-PRIM FAIL {kind}: rows {rows} equal {equal}, expected {expected}");
            ok = false;
        }
    }
    println!("G-HASH-PRIM: {}", if ok { "PASS" } else { "FAIL" });
    assert!(ok, "G-HASH-PRIM failed");
}

/// Gate G-HASH-IDS: the rows of S2's id probe (`OXILEAN_HASH_ID_VECTORS`): `hash (FVarId.mk n)`,
/// `hash (MVarId.mk n)`, `hash (LMVarId.mk n)` = `mixHash 0 (Name.hash n)` (derived
/// `Hashable`, `Lean/Elab/Deriving/Hashable.lean:41-55`). The kinds and their inputs are those
/// `tools/lean-library-dump/RECORDS.md` section 7 documents for the probe; a kind this gate does
/// not know is reported, and the gate fails if it finds no id row at all.
#[test]
#[ignore = "reads the id hash vectors of the corpus (OXILEAN_HASH_ID_VECTORS)"]
fn g_hash_ids() {
    let path = match std::env::var("OXILEAN_HASH_ID_VECTORS") {
        Ok(p) => p,
        Err(_) => panic!("set OXILEAN_HASH_ID_VECTORS to the id probe's vector file"),
    };
    let mut counts: BTreeMap<String, KindCount> = BTreeMap::new();
    let mut examples: Vec<String> = Vec::new();
    for (kind, input, value) in read_rows(&path) {
        let c = counts.entry(kind.clone()).or_default();
        c.rows += 1;
        let got = JsonParser::parse(&input).and_then(|j| id_port_value(&kind, &j));
        match (got, value.parse::<u64>()) {
            (Ok(Some(g)), Ok(w)) if g == w => c.equal += 1,
            (Ok(Some(g)), Ok(w)) => {
                c.unequal += 1;
                if examples.len() < 10 {
                    examples.push(format!("UNEQUAL {kind} {input} lean={w} port={g}"));
                }
            }
            (got, want) => {
                c.unparsed += 1;
                if examples.len() < 10 {
                    examples.push(format!("UNPARSED {kind} {input}: {got:?} {want:?}"));
                }
            }
        }
    }
    // The probe's kinds and row counts (RECORDS.md section 7; ids/check.report.txt: 1,024 names,
    // 11 id kinds, + their name rows), written before the first run.
    let expected_kinds = [
        "expr_fvar",
        "expr_fvar_data",
        "expr_mvar",
        "expr_mvar_data",
        "expr_sort_lmvar",
        "expr_sort_lmvar_data",
        "fvar_id",
        "level_mvar",
        "level_mvar_data",
        "lmvar_id",
        "mvar_id",
        "name",
    ];
    let mut ok = counts.len() == expected_kinds.len()
        && expected_kinds
            .iter()
            .all(|k| counts.get(*k).is_some_and(|c| c.rows == 1_024));
    for (kind, c) in &counts {
        println!(
            "G-HASH-IDS\t{kind}\trows={}\tequal={}\tunequal={}\tunparsed={}",
            c.rows, c.equal, c.unequal, c.unparsed
        );
        ok &= c.rows > 0 && c.equal == c.rows;
    }
    for e in &examples {
        println!("{e}");
    }
    println!("G-HASH-IDS: {}", if ok { "PASS" } else { "FAIL" });
    assert!(ok, "G-HASH-IDS failed");
}

/// The kernel's value for one id-probe row (kinds of `RECORDS.md` section 7, written by S2):
/// the id hashes (`ids.rs`), the expression and level forms over them as functions of the
/// id's name (`lean_hash::expr::{fvar_hash, mvar_hash, sort_hash}`,
/// `lean_hash::level::level_mvar_hash`; the kernel's `Expr` has no name-based `FVar`/`MVar`
/// before step S6, which gates `Node::new` on the same rows), and the data words
/// (`lean_hash::expr::mk_data`, `lean_hash::level::level_mk_data`: depth and range 0).
fn id_port_value(kind: &str, input: &Json) -> Result<Option<u64>, String> {
    use oxilean_kernel::lean_hash::expr::{fvar_hash, mk_data, mvar_hash, sort_hash};
    use oxilean_kernel::lean_hash::level::{level_mk_data, level_mvar_hash};
    let key = json_str(input)?;
    let mut wide = 0usize;
    let name_hash = name_key_hash(key, &mut wide)?;
    let id = id_hash(name_hash);
    let missing = || "data word out of range".to_string();
    let v = match kind {
        "name" => name_hash,
        "fvar_id" | "mvar_id" | "lmvar_id" => id,
        "expr_fvar" => u64::from(fvar_hash(id)),
        "expr_mvar" => u64::from(mvar_hash(id)),
        "level_mvar" => u64::from(level_mvar_hash(id)),
        "expr_sort_lmvar" => u64::from(sort_hash(level_mvar_hash(id))),
        "expr_fvar_data" => {
            mk_data(fvar_hash(id), 0, 0, true, false, false, false).ok_or_else(missing)?
        }
        "expr_mvar_data" => {
            mk_data(mvar_hash(id), 0, 0, false, true, false, false).ok_or_else(missing)?
        }
        "level_mvar_data" => {
            level_mk_data(u64::from(level_mvar_hash(id)), 0, true, false).ok_or_else(missing)?
        }
        "expr_sort_lmvar_data" => mk_data(
            sort_hash(level_mvar_hash(id)),
            0,
            0,
            false,
            false,
            true,
            false,
        )
        .ok_or_else(missing)?,
        _ => return Err(format!("unknown id kind {kind}")),
    };
    Ok(Some(v))
}
