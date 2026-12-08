//! **Applying an [`AntiquotUse`] on both sides** (W10, decision N4.2 of the native design; step
//! S0b).
//!
//! A native whose Lean body applies `mkAntiquot` (`Lean/Parser/Basic.lean:1861-1872`) declares
//! each application once as an [`AntiquotUse`] constant with Lean's arguments (defaults written
//! out). From that one constant:
//!
//! * the **function side** ([`AntiquotUse::function`]) is `withAntiquotFn antiquotP.fn p
//!   (antiquotBehavior := …)` (`Basic.lean:1874-1882`) with `antiquotP` the toolchain's own
//!   `mkAntiquot` evaluated from its `def` record by the environment of the run
//!   ([`crate::engine::toolchain::toolchain_fn`] of [`AntiquotUse::app`], the mechanism of GK-1
//!   that `fieldIdx` uses); nothing of `mkAntiquot` is written in Rust;
//! * the **information side** ([`AntiquotUse::info_around`]) is `orelseInfo antiquotP.info
//!   p.info` only where Lean's information expression of the native contains the antiquotation's
//!   ([`AntiquotUse::in_info`]: `jsxText` through `withAntiquot`, `contentWith` through
//!   `orelseInfo antiquotP.info`); `antiquotP.info` is
//!   [`crate::grammar::combinators::mk_antiquot`], which gate G-AQ (`tests/native_antiquot.rs`)
//!   holds equal to the information of the toolchain's `mkAntiquot` record for every use.
//!
//! A use whose name is `""` takes the name from an argument of the native (`scriptParser`'s
//! `antiquotName`, `Mathlib/Util/Superscript.lean:191`): its methods need that argument, the
//! others refuse one.

use super::registry::{AntiquotBehavior, AntiquotUse};
use crate::engine::choice::{with_antiquot_fn, OrElseOnAntiquotBehavior};
use crate::engine::toolchain::{toolchain_fn, ToolchainApp};
use crate::grammar::combinators::mk_antiquot;
use crate::grammar::CompileError;
use crate::name::Name;
use crate::parser::{ParserFn, ParserInfo};

impl AntiquotBehavior {
    /// The `OrElseOnAntiquotBehavior` of the `withAntiquotFn` call: `Default` is
    /// `withAntiquotFn`'s default `takeLongest` (`Lean/Parser/Basic.lean:1874`; not
    /// `orelseFnCore`'s default `merge`), `AcceptLhs` is `acceptLhs`.
    pub fn or_else(self) -> OrElseOnAntiquotBehavior {
        match self {
            AntiquotBehavior::Default => OrElseOnAntiquotBehavior::TakeLongest,
            AntiquotBehavior::AcceptLhs => OrElseOnAntiquotBehavior::AcceptLhs,
        }
    }
}

impl AntiquotUse {
    /// The first argument of `mkAntiquot`: [`AntiquotUse::name`], or `arg` when the name is
    /// `""` (an argument of the native). An error when a `""` use gets no argument or a named
    /// use gets one.
    pub fn resolve_name<'a>(&'a self, arg: Option<&'a str>) -> Result<&'a str, CompileError> {
        match (self.name, arg) {
            ("", Some(arg)) => Ok(arg),
            ("", None) => Err(CompileError::Unbound(format!(
                "the antiquotation name of the use at {} (an argument of the native)",
                self.lean
            ))),
            (name, None) => Ok(name),
            (name, Some(arg)) => Err(CompileError::Unbound(format!(
                "the use at {} has the fixed name {name:?}; the argument {arg:?} was given",
                self.lean
            ))),
        }
    }

    /// The kind as a name ([`AntiquotUse::kind`] is `Name.toString` form).
    pub fn kind_name(&self) -> Name {
        Name::dotted(self.kind)
    }

    /// `mkAntiquot name kind anonymous isPseudoKind` as a toolchain application (every argument
    /// written out, [`ToolchainApp::mk_antiquot`]).
    pub fn app(&self, arg: Option<&str>) -> Result<ToolchainApp, CompileError> {
        Ok(ToolchainApp::mk_antiquot(
            self.resolve_name(arg)?,
            self.kind_name(),
            self.anonymous,
            self.is_pseudo_kind,
        ))
    }

    /// The information of the antiquotation parser `antiquotP.info`
    /// ([`crate::grammar::combinators::mk_antiquot`] with this use's arguments).
    pub fn info(&self, arg: Option<&str>) -> Result<ParserInfo, CompileError> {
        Ok(mk_antiquot(
            self.resolve_name(arg)?,
            &self.kind_name(),
            self.anonymous,
            self.is_pseudo_kind,
        ))
    }

    /// The information of the native around `p`: `orelseInfo antiquotP.info p` when
    /// [`AntiquotUse::in_info`], `p` unchanged otherwise (Lean's information expression of the
    /// native does not contain the antiquotation's).
    pub fn info_around(
        &self,
        arg: Option<&str>,
        p: &ParserInfo,
    ) -> Result<ParserInfo, CompileError> {
        if self.in_info {
            Ok(ParserInfo::orelse(&self.info(arg)?, p))
        } else {
            self.resolve_name(arg)?;
            Ok(p.clone())
        }
    }

    /// The function of the native around `p`: `withAntiquotFn antiquotP.fn p (antiquotBehavior
    /// := …)` (`Lean/Parser/Basic.lean:1874-1882`), `antiquotP` the toolchain's `mkAntiquot`
    /// record applied by the environment of the run.
    pub fn function(&self, arg: Option<&str>, p: ParserFn) -> Result<ParserFn, CompileError> {
        Ok(with_antiquot_fn(
            toolchain_fn(self.app(arg)?),
            p,
            self.behavior.or_else(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::toolchain::{ToolchainArg, MK_ANTIQUOT};

    const NAMED: AntiquotUse = AntiquotUse {
        name: "jsxText",
        kind: "ProofWidgets.Jsx.jsxText",
        anonymous: true,
        is_pseudo_kind: false,
        behavior: AntiquotBehavior::Default,
        in_info: true,
        lean: "test",
    };

    const FROM_ARG: AntiquotUse = AntiquotUse {
        name: "",
        kind: "term",
        anonymous: true,
        is_pseudo_kind: true,
        behavior: AntiquotBehavior::AcceptLhs,
        in_info: false,
        lean: "test",
    };

    #[test]
    fn the_application_writes_every_argument() {
        let app = NAMED.app(None).map_err(|e| e.to_string());
        let want = ToolchainApp {
            decl: Name::dotted(MK_ANTIQUOT),
            args: vec![
                ToolchainArg::Str("jsxText".to_owned()),
                ToolchainArg::Name(Name::dotted("ProofWidgets.Jsx.jsxText")),
                ToolchainArg::Bool(true),
                ToolchainArg::Bool(false),
            ],
        };
        assert_eq!(app, Ok(want));
        let app = FROM_ARG.app(Some("superscript")).map_err(|e| e.to_string());
        let want = ToolchainApp::mk_antiquot("superscript", Name::mk_simple("term"), true, true);
        assert_eq!(app, Ok(want));
    }

    #[test]
    fn the_name_comes_from_the_use_or_from_the_native() {
        assert!(FROM_ARG.app(None).is_err());
        assert!(NAMED.app(Some("other")).is_err());
        assert!(FROM_ARG.info_around(None, &ParserInfo::default()).is_err());
        assert_eq!(
            FROM_ARG.resolve_name(Some("subscript")).ok(),
            Some("subscript")
        );
    }

    #[test]
    fn the_behaviour_is_with_antiquot_fns() {
        assert_eq!(
            AntiquotBehavior::Default.or_else(),
            OrElseOnAntiquotBehavior::TakeLongest
        );
        assert_eq!(
            AntiquotBehavior::AcceptLhs.or_else(),
            OrElseOnAntiquotBehavior::AcceptLhs
        );
    }

    /// `in_info`: the antiquotation's information in front of `p`'s (its kind collected), or
    /// `p`'s alone.
    #[test]
    fn the_information_contains_the_antiquotation_only_in_info() {
        let p = ParserInfo::default();
        let with = NAMED.info_around(None, &p).map(|i| i.kinds());
        let antiquot_kind = Name::dotted("ProofWidgets.Jsx.jsxText.antiquot");
        assert!(with.map(|k| k.contains(&antiquot_kind)).unwrap_or(false));
        let without = FROM_ARG
            .info_around(Some("superscript"), &p)
            .map(|i| (i.kinds().len(), i.tokens().len()));
        assert_eq!(without.ok(), Some((0, 0)));
    }
}
