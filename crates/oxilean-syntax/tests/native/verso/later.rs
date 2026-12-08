//! The cases of the author step AV1a that need a function of a LATER Verso step (orchestrator's
//! decision for V1a: "unported inside a step"): `(case id, the step that ports it, the Lean
//! function the case names)`. Written before the first replay from the case expressions and
//! the cut of decision N6.3 (`unorderedMarkersFn`, `numberingFn`, `blockOpenerFn`, `skipBlock`,
//! `skipToNewline`: V1b; `recoverBlockAtErrPos`: V3a, a function map without a port, so its
//! named gap; `roleFn`, `guardSameLine`, `nameArgWhitespace`: V3b; `documentFn` and the doc
//! comment wrappers under `doc.verso` (the native `versoCommentBody`, `NotPorted`): V2). A later
//! step removes the entries it ports; the list is empty at the end of the track. Step V1b
//! removed its 47 entries (`unorderedMarkersFn`, `numberingFn`, `blockOpenerFn`, `skipBlock`,
//! `skipToNewline`) and added the list of the author step AV1b, [`later_av1b`]. Step V2 ported
//! `documentFn` and the doc comment wrapper with the other parts as stubs (decision N6.3): its
//! entries that replay identical are gone, the others are pinned to the step of the part stub
//! they reach (in all three lists); it added the list of AV2, [`later_av2`]. Step V3a ported
//! emphasis, bold, code, math and the recovery helpers: the entries pinned to V3a that replay
//! identical are gone, the others re-pinned to the part they reach (all four lists); it added
//! the list of AV3a, [`later_av3a`]. Step V3b ported links, footnotes, images, roles and the
//! arguments, and made the stubs `blockCommandFn` and `footnoteRefFn` follow rule 1 of the stub
//! rule: every list re-pinned from the replay (identical entries gone, the others to the part
//! they reach, or `G-DEPTH` where the nesting reaches the native depth guard, which Lean does not
//! have); it added the list of AV3b, [`later_av3b`].
pub const LATER: &[(&str, &str, &str)] = &[];

/// The cases of the author step AV1b that need a function of a later step
/// (`later_av1b.tsv`: case id, step, function), as [`LATER`].
pub fn later_av1b() -> Vec<(&'static str, &'static str, &'static str)> {
    LATER_AV1B
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?, f.next()?, f.next()?))
        })
        .collect()
}

/// The text of `later_av1b.tsv`.
const LATER_AV1B: &str = include_str!("later_av1b.tsv");

/// The cases of the author step AV1c that need a function of a later step
/// (`later_av1c.tsv`: case id, step, function), as [`LATER`]. Step V1c also removed the 59
/// `linebreakFn` entries of [`later_av1b`].
pub fn later_av1c() -> Vec<(&'static str, &'static str, &'static str)> {
    LATER_AV1C
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?, f.next()?, f.next()?))
        })
        .collect()
}

/// The text of `later_av1c.tsv`.
const LATER_AV1C: &str = include_str!("later_av1c.tsv");

/// The cases of the author step AV2 that are not identical after step V2 (`later_av2.tsv`:
/// case id, step, function), as [`LATER`].
pub fn later_av2() -> Vec<(&'static str, &'static str, &'static str)> {
    LATER_AV2
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?, f.next()?, f.next()?))
        })
        .collect()
}

/// The text of `later_av2.tsv`.
const LATER_AV2: &str = include_str!("later_av2.tsv");

/// The cases of the author step AV3a that are not identical after step V3a (`later_av3a.tsv`:
/// case id, the step that ports the part, the part), as [`LATER`].
pub fn later_av3a() -> Vec<(&'static str, &'static str, &'static str)> {
    LATER_AV3A
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?, f.next()?, f.next()?))
        })
        .collect()
}

/// The text of `later_av3a.tsv`.
const LATER_AV3A: &str = include_str!("later_av3a.tsv");

/// The cases of the author step AV3b that are not identical after step V3b (`later_av3b.tsv`:
/// case id, the step that ports the part or `G-DEPTH` for the named depth limit of the native
/// guard, the part), as [`LATER`].
pub fn later_av3b() -> Vec<(&'static str, &'static str, &'static str)> {
    LATER_AV3B
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?, f.next()?, f.next()?))
        })
        .collect()
}

/// The text of `later_av3b.tsv`.
const LATER_AV3B: &str = include_str!("later_av3b.tsv");

/// The cases of the author step AV4 that are not identical after step V4 (`later_av4.tsv`:
/// case id, the step that ports the part or `G-DEPTH` for the named depth limit of the native
/// guard, the part), as [`LATER`].
pub fn later_av4() -> Vec<(&'static str, &'static str, &'static str)> {
    LATER_AV4
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?, f.next()?, f.next()?))
        })
        .collect()
}

/// The text of `later_av4.tsv`.
const LATER_AV4: &str = include_str!("later_av4.tsv");

/// The cases of the author step AV5 that are not identical after step V5 (`later_av5.tsv`:
/// case id, `G-DEPTH` for the named depth limit of the native guard, the part), as [`LATER`].
pub fn later_av5() -> Vec<(&'static str, &'static str, &'static str)> {
    LATER_AV5
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?, f.next()?, f.next()?))
        })
        .collect()
}

/// The text of `later_av5.tsv`.
const LATER_AV5: &str = include_str!("later_av5.tsv");
