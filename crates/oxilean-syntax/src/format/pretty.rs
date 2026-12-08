//! `Std.Format` (`Init/Data/Format/Basic.lean`, Lean v4.37.0-rc1): the document type and its
//! pretty printer (`Format.pretty`, a Wadler-style printer with `allOrNone` and `fill` groups),
//! ported line by line.
//!
//! Lean's `be` and `spaceUptoLine'` recurse over lists of work groups whose head is the group
//! being printed; here the lists are vectors with the head at the end (the next item of a group
//! is the last of its vector), and the recursion is a loop. The arithmetic is Lean's: the
//! indentation and the `m` of `spaceUptoLine` are integers (`Int`), widths and columns natural
//! numbers whose subtraction stops at 0 (`Nat`), and lengths count characters (code points),
//! not bytes. Tags (`Format.tag`) are kept in the tree; the printer of `pretty` ignores them, as
//! Lean's `StateM` instance does.

use crate::engine::faults::{active, EngineFault};

/// `Std.Format.FlattenBehavior`: how a group that does not fit is broken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlattenBehavior {
    /// `allOrNone`: every `line` of the group breaks, or none does.
    AllOrNone,
    /// `fill`: each `line` breaks only when what follows it up to the next `line` does not fit.
    Fill,
}

/// `Std.Format`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum Format {
    /// `nil`: nothing.
    #[default]
    Nil,
    /// `line`: a space when the enclosing group is flattened, else a newline with the current
    /// indentation.
    Line,
    /// `align force`: pads to the current indentation, or breaks the line when the column is
    /// already past it (in a flattened group only when `force`).
    Align(bool),
    /// `text s`: the string, whose newlines break the line (`pushNewline` with the indentation).
    Text(String),
    /// `nest indent f`: `f` with the indentation changed by `indent`.
    Nest(i64, Box<Format>),
    /// `append f₁ f₂`.
    Append(Box<Format>, Box<Format>),
    /// `group f behavior`: flattened when it fits on the rest of the line.
    Group(Box<Format>, FlattenBehavior),
    /// `tag t f`: `f` marked with `t` (no effect on the text).
    Tag(u64, Box<Format>),
}

impl Format {
    /// `Format.text s` (also the coercion from `String`).
    pub fn text(s: impl Into<String>) -> Format {
        Format::Text(s.into())
    }

    /// `f₁ ++ f₂`.
    pub fn append(self, other: Format) -> Format {
        Format::Append(Box::new(self), Box::new(other))
    }

    /// `Format.nest indent f`.
    pub fn nest(indent: i64, f: Format) -> Format {
        Format::Nest(indent, Box::new(f))
    }

    /// `Format.group f` (behaviour `allOrNone`).
    pub fn group(f: Format) -> Format {
        Format::Group(Box::new(f), FlattenBehavior::AllOrNone)
    }

    /// `Format.fill f`: `group f (behavior := fill)`.
    pub fn fill(f: Format) -> Format {
        Format::Group(Box::new(f), FlattenBehavior::Fill)
    }

    /// `Format.bracket l f r`: `group (nest l.length (l ++ f ++ r))`.
    pub fn bracket(l: &str, f: Format, r: &str) -> Format {
        let indent = i64::try_from(l.chars().count()).unwrap_or(i64::MAX);
        Format::group(Format::nest(
            indent,
            Format::text(l).append(f).append(Format::text(r)),
        ))
    }

    /// `Format.paren f`: `bracket "(" f ")"`.
    pub fn paren(f: Format) -> Format {
        Format::bracket("(", f, ")")
    }

    /// `Format.sbracket f`: `bracket "[" f "]"`.
    pub fn sbracket(f: Format) -> Format {
        Format::bracket("[", f, "]")
    }

    /// `Format.bracketFill l f r`: `fill (nest l.length (l ++ f ++ r))`.
    pub fn bracket_fill(l: &str, f: Format, r: &str) -> Format {
        let indent = i64::try_from(l.chars().count()).unwrap_or(i64::MAX);
        Format::fill(Format::nest(
            indent,
            Format::text(l).append(f).append(Format::text(r)),
        ))
    }

    /// `Format.joinSep xs sep`: `nil`, the one element, or the elements separated by `sep`
    /// (`as.foldl (· ++ sep ++ ·) a`, nested to the left).
    pub fn join_sep(items: Vec<Format>, sep: &Format) -> Format {
        let mut items = items.into_iter();
        let Some(first) = items.next() else {
            return Format::Nil;
        };
        items.fold(first, |acc, item| acc.append(sep.clone()).append(item))
    }

    /// `Format.join xs`: `xs.foldl (· ++ ·) ""`.
    pub fn join(items: Vec<Format>) -> Format {
        items
            .into_iter()
            .fold(Format::text(""), |acc, item| acc.append(item))
    }

    /// `Format.isEmpty`.
    pub fn is_empty(&self) -> bool {
        match self {
            Format::Nil | Format::Align(_) => true,
            Format::Line => false,
            Format::Text(s) => s.is_empty(),
            Format::Nest(_, f) | Format::Group(f, _) | Format::Tag(_, f) => f.is_empty(),
            Format::Append(a, b) => a.is_empty() && b.is_empty(),
        }
    }

    /// `Format.pretty f width indent column`: the text at width `width`, with the indentation
    /// `indent`, the printer starting at column `column` (`ToString Format` is
    /// `pretty f` with [`DEF_WIDTH`], 0 and 0).
    pub fn pretty(&self, width: usize, indent: usize, column: usize) -> String {
        let mut printer = Printer {
            out: String::new(),
            column,
            width,
        };
        let groups = vec![WorkGroup {
            fla: FlattenAllowability::Disallow,
            flb: FlattenBehavior::AllOrNone,
            items: vec![WorkItem {
                f: Piece::Fmt(self),
                indent: i64::try_from(indent).unwrap_or(i64::MAX),
            }],
        }];
        printer.be(groups);
        printer.out
    }
}

/// `Std.Format.defWidth`.
pub const DEF_WIDTH: usize = 120;

/// `SpaceResult`.
#[derive(Clone, Copy, Debug, Default)]
struct SpaceResult {
    found_line: bool,
    found_flattened_hard_line: bool,
    space: usize,
}

/// `merge w r₁ r₂`.
fn merge(w: usize, r1: SpaceResult, r2: impl FnOnce(usize) -> SpaceResult) -> SpaceResult {
    if r1.space > w || r1.found_line {
        r1
    } else {
        let r2 = r2(w - r1.space);
        SpaceResult {
            space: r1.space + r2.space,
            ..r2
        }
    }
}

/// A format to print: a node of the tree, or the rest of a text after a newline (Lean builds
/// `text (s.extract (s.next p) s.endPos)`).
#[derive(Clone, Copy, Debug)]
enum Piece<'a> {
    Fmt(&'a Format),
    Text(&'a str),
}

/// The `text` rule of `spaceUptoLine`: the characters up to the first newline.
fn text_space(s: &str, flatten: bool) -> SpaceResult {
    match s.find('\n') {
        None => SpaceResult {
            space: s.chars().count(),
            ..SpaceResult::default()
        },
        Some(p) => SpaceResult {
            found_line: true,
            found_flattened_hard_line: flatten,
            space: s[..p].chars().count(),
        },
    }
}

/// `spaceUptoLine f flatten m w`.
fn space_upto_line(f: &Format, flatten: bool, m: i64, w: usize) -> SpaceResult {
    match f {
        Format::Nil => SpaceResult::default(),
        Format::Line => {
            if flatten {
                SpaceResult {
                    space: 1,
                    ..SpaceResult::default()
                }
            } else {
                SpaceResult {
                    found_line: true,
                    ..SpaceResult::default()
                }
            }
        }
        Format::Align(force) => {
            if flatten && !force {
                SpaceResult::default()
            } else if int_of(w) < m {
                SpaceResult {
                    space: to_nat(m - int_of(w)),
                    ..SpaceResult::default()
                }
            } else {
                SpaceResult {
                    found_line: true,
                    ..SpaceResult::default()
                }
            }
        }
        Format::Text(s) => text_space(s, flatten),
        Format::Append(a, b) => merge(w, space_upto_line(a, flatten, m, w), |w| {
            space_upto_line(b, flatten, m, w)
        }),
        Format::Nest(n, f) => space_upto_line(f, flatten, m - n, w),
        Format::Group(f, _) => space_upto_line(f, true, m, w),
        Format::Tag(_, f) => space_upto_line(f, flatten, m, w),
    }
}

fn space_upto_line_piece(piece: Piece<'_>, flatten: bool, m: i64, w: usize) -> SpaceResult {
    match piece {
        Piece::Fmt(f) => space_upto_line(f, flatten, m, w),
        Piece::Text(s) => text_space(s, flatten),
    }
}

/// A natural number as an integer.
fn int_of(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// `Int.toNat`: 0 for a negative integer.
fn to_nat(i: i64) -> usize {
    usize::try_from(i.max(0)).unwrap_or(usize::MAX)
}

/// `WorkItem` (without the active tags, which only the tag callbacks read).
#[derive(Clone, Copy, Debug)]
struct WorkItem<'a> {
    f: Piece<'a>,
    indent: i64,
}

/// `FlattenAllowability`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlattenAllowability {
    Allow(bool),
    Disallow,
}

impl FlattenAllowability {
    fn should_flatten(self) -> bool {
        self == FlattenAllowability::Allow(true)
    }
}

/// `WorkGroup`; the next item is the last of `items`.
#[derive(Clone, Debug)]
struct WorkGroup<'a> {
    fla: FlattenAllowability,
    flb: FlattenBehavior,
    items: Vec<WorkItem<'a>>,
}

/// `spaceUptoLine' gs col w` over the groups `groups` given head first (each group's items in
/// printing order).
fn space_upto_line_groups<'g, 'a: 'g>(
    groups: impl Iterator<Item = &'g WorkGroup<'a>>,
    col: usize,
    w: usize,
) -> SpaceResult {
    let mut total = 0usize;
    let mut w = w;
    for g in groups {
        let flatten = g.fla.should_flatten();
        for item in g.items.iter().rev() {
            let m = int_of(w + col) - item.indent;
            let r = space_upto_line_piece(item.f, flatten, m, w);
            if r.space > w || r.found_line {
                return SpaceResult {
                    space: total + r.space,
                    ..r
                };
            }
            total += r.space;
            w -= r.space;
        }
    }
    SpaceResult {
        space: total,
        ..SpaceResult::default()
    }
}

/// The state of `pretty` (`State` with `out` and `column`) and the width.
struct Printer {
    out: String,
    column: usize,
    width: usize,
}

impl Printer {
    fn push_output(&mut self, s: &str) {
        self.out.push_str(s);
        self.column += s.chars().count();
    }

    fn push_newline(&mut self, indent: usize) {
        self.out.push('\n');
        self.out.extend(std::iter::repeat_n(' ', indent));
        self.column = indent;
    }

    /// The allowability `pushGroup flb items gs w` gives the new group: whether it fits, measured
    /// from the current column with the rest `rest` (head last) after it.
    fn fits(
        &self,
        flb: FlattenBehavior,
        items: &[WorkItem<'_>],
        rest: &[WorkGroup<'_>],
        w: usize,
    ) -> bool {
        let k = self.column;
        let probe = WorkGroup {
            fla: FlattenAllowability::Allow(flb == FlattenBehavior::AllOrNone),
            flb,
            items: items.to_vec(),
        };
        let wk = w.saturating_sub(k);
        let r = space_upto_line_groups(std::iter::once(&probe), k, wk);
        let r2 = merge(wk, r, |w2| space_upto_line_groups(rest.iter().rev(), k, w2));
        if active(&EngineFault::FormatIgnoresWidth) {
            // Planted fault: the width is not looked at.
            return !r.found_flattened_hard_line;
        }
        !r.found_flattened_hard_line && r2.space <= wk
    }

    /// `pushGroup flb items gs w`: the group of `items` measured and put on top of `groups`.
    fn push_group<'a>(
        &self,
        flb: FlattenBehavior,
        items: Vec<WorkItem<'a>>,
        groups: &mut Vec<WorkGroup<'a>>,
        w: usize,
    ) {
        let fits = self.fits(flb, &items, groups, w);
        groups.push(WorkGroup {
            fla: FlattenAllowability::Allow(fits),
            flb,
            items,
        });
    }

    /// `be w gs`.
    fn be(&mut self, mut groups: Vec<WorkGroup<'_>>) {
        let w = self.width;
        while let Some(g) = groups.last_mut() {
            let Some(item) = g.items.pop() else {
                groups.pop();
                continue;
            };
            let fla = g.fla;
            let flb = g.flb;
            let f = match item.f {
                Piece::Text(s) => {
                    self.text(s, item, &mut groups, w);
                    continue;
                }
                Piece::Fmt(f) => f,
            };
            match f {
                Format::Nil => {}
                Format::Tag(_, inner) => g.items.push(WorkItem {
                    f: Piece::Fmt(inner),
                    ..item
                }),
                Format::Append(a, b) => {
                    g.items.push(WorkItem {
                        f: Piece::Fmt(b),
                        ..item
                    });
                    g.items.push(WorkItem {
                        f: Piece::Fmt(a),
                        ..item
                    });
                }
                Format::Nest(n, inner) => g.items.push(WorkItem {
                    f: Piece::Fmt(inner),
                    indent: item.indent + n,
                }),
                Format::Text(s) => self.text(s, item, &mut groups, w),
                Format::Line => match flb {
                    FlattenBehavior::AllOrNone => {
                        if fla.should_flatten() {
                            self.push_output(" ");
                        } else {
                            self.push_newline(to_nat(item.indent));
                        }
                    }
                    FlattenBehavior::Fill => {
                        // The current group is replaced by one of the remaining items, measured
                        // with one column less for the space (`w - " ".length`).
                        let Some(g) = groups.pop() else {
                            continue;
                        };
                        let items = g.items;
                        if fla.should_flatten()
                            && self.fits(
                                FlattenBehavior::Fill,
                                &items,
                                &groups,
                                w.saturating_sub(1),
                            )
                        {
                            self.push_output(" ");
                            groups.push(WorkGroup {
                                fla: FlattenAllowability::Allow(true),
                                flb: FlattenBehavior::Fill,
                                items,
                            });
                        } else {
                            self.push_newline(to_nat(item.indent));
                            self.push_group(FlattenBehavior::Fill, items, &mut groups, w);
                        }
                    }
                },
                Format::Align(force) => {
                    if fla.should_flatten() && !force {
                        continue;
                    }
                    let k = int_of(self.column);
                    if k < item.indent {
                        let pad = to_nat(item.indent - k);
                        self.push_output(&" ".repeat(pad));
                    } else {
                        self.push_newline(to_nat(item.indent));
                    }
                }
                Format::Group(inner, inner_flb) => {
                    let inner_item = WorkItem {
                        f: Piece::Fmt(inner),
                        ..item
                    };
                    if fla.should_flatten() {
                        g.items.push(inner_item);
                    } else {
                        self.push_group(*inner_flb, vec![inner_item], &mut groups, w);
                    }
                }
            }
        }
    }

    /// The `text s` case of `be`, `item` already taken from the head group of `groups`.
    fn text<'a>(
        &mut self,
        s: &'a str,
        item: WorkItem<'a>,
        groups: &mut Vec<WorkGroup<'a>>,
        w: usize,
    ) {
        let Some(p) = s.find('\n') else {
            self.push_output(s);
            return;
        };
        self.push_output(&s[..p]);
        self.push_newline(to_nat(item.indent));
        let rest = WorkItem {
            f: Piece::Text(&s[p + 1..]),
            ..item
        };
        let Some(mut g) = groups.pop() else {
            return;
        };
        g.items.push(rest);
        if g.fla == FlattenAllowability::Disallow {
            groups.push(g);
        } else {
            self.push_group(g.flb, g.items, groups, w);
        }
    }
}
