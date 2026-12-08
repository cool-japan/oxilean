//! **The antiquotations of the Quot natives** (`Lean/DocString/Syntax.lean:641-850`, step Q2):
//! one [`AntiquotUse`] per `mkAntiquot` application in the body of a native (decision N4.2 point 2;
//! the orchestrator's decision for step Q2: every `nodeWithAntiquot` of a Quot function is declared
//! on the native whose body applies it, as Q1 did for `inlineCode`).
//!
//! * `inline` (`:645`) and `block` (`:791`): `withAntiquotFn (mkAntiquot "inline"/"block" kind
//!   (isPseudoKind := true)).fn alts.fn (antiquotBehavior := .acceptLhs)`; `anonymous` is Lean's
//!   default `true`.
//! * Every other row: `nodeWithAntiquot name kind p` (`Lean/Parser/Basic.lean:1936-1937`) =
//!   `withAntiquot (mkAntiquot name kind (anonymous := false)) (node kind p)`; `withAntiquot` is
//!   `withAntiquotFn` with its default behaviour `takeLongest` ([`AntiquotBehavior::Default`]).
//!   `ListItem.item` (`:798`, in `listItemQuot`, also run by `ul`/`ol` with their markers) and
//!   `DescItem.item` (`:802`, in `descItemQuot`, also run by `dl`) are declared on the constants
//!   `ListItem.item` and `DescItem.item` only: they are the natives whose own function is that
//!   Quot function.
//!
//! The information of every one of these natives is `{ fn := … }`'s, the empty one, so `in_info`
//! is false everywhere.

use crate::native::registry::{AntiquotBehavior, AntiquotUse};

/// `inlineQuot`'s antiquotation (`Syntax.lean:645`).
pub const INLINE_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "inline",
    kind: "Lean.Doc.Parser.inline",
    anonymous: true,
    is_pseudo_kind: true,
    behavior: AntiquotBehavior::AcceptLhs,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:645",
};

/// `blockQuot`'s antiquotation (`Syntax.lean:791`).
pub const BLOCK_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "block",
    kind: "Lean.Doc.Parser.block",
    anonymous: true,
    is_pseudo_kind: true,
    behavior: AntiquotBehavior::AcceptLhs,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:791",
};

/// `nodeWithAntiquot "text" `Lean.Doc.Parser.Inline.text` (`Syntax.lean:649`).
pub const TEXT_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "text",
    kind: "Lean.Doc.Parser.Inline.text",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:649",
};

/// `nodeWithAntiquot "emph" `Lean.Doc.Parser.Inline.emph` (`Syntax.lean:652`).
pub const EMPH_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "emph",
    kind: "Lean.Doc.Parser.Inline.emph",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:652",
};

/// `nodeWithAntiquot "bold" `Lean.Doc.Parser.Inline.bold` (`Syntax.lean:656`).
pub const BOLD_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "bold",
    kind: "Lean.Doc.Parser.Inline.bold",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:656",
};

/// `nodeWithAntiquot "display_math" `Lean.Doc.Parser.Inline.display_math` (`Syntax.lean:660`).
pub const DISPLAY_MATH_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "display_math",
    kind: "Lean.Doc.Parser.Inline.display_math",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:660",
};

/// `nodeWithAntiquot "inline_math" `Lean.Doc.Parser.Inline.inline_math` (`Syntax.lean:664`).
pub const INLINE_MATH_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "inline_math",
    kind: "Lean.Doc.Parser.Inline.inline_math",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:664",
};

/// `nodeWithAntiquot "link" `Lean.Doc.Parser.Inline.link` (`Syntax.lean:671`).
pub const LINK_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "link",
    kind: "Lean.Doc.Parser.Inline.link",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:671",
};

/// `nodeWithAntiquot "image" `Lean.Doc.Parser.Inline.image` (`Syntax.lean:675`).
pub const IMAGE_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "image",
    kind: "Lean.Doc.Parser.Inline.image",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:675",
};

/// `nodeWithAntiquot "footnote" `Lean.Doc.Parser.Inline.footnote` (`Syntax.lean:679`).
pub const FOOTNOTE_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "footnote",
    kind: "Lean.Doc.Parser.Inline.footnote",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:679",
};

/// `nodeWithAntiquot "linebreak" `Lean.Doc.Parser.Inline.linebreak` (`Syntax.lean:683`).
pub const LINEBREAK_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "linebreak",
    kind: "Lean.Doc.Parser.Inline.linebreak",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:683",
};

/// `nodeWithAntiquot "role" `Lean.Doc.Parser.Inline.role` (`Syntax.lean:686`).
pub const ROLE_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "role",
    kind: "Lean.Doc.Parser.Inline.role",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:686",
};

/// `nodeWithAntiquot "para" `Lean.Doc.Parser.Block.para` (`Syntax.lean:795`).
pub const PARA_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "para",
    kind: "Lean.Doc.Parser.Block.para",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:795",
};

/// `nodeWithAntiquot "ListItem.item" `Lean.Doc.Parser.ListItem.item` (`Syntax.lean:798`).
pub const LIST_ITEM_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "ListItem.item",
    kind: "Lean.Doc.Parser.ListItem.item",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:798",
};

/// `nodeWithAntiquot "DescItem.item" `Lean.Doc.Parser.DescItem.item` (`Syntax.lean:802`).
pub const DESC_ITEM_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "DescItem.item",
    kind: "Lean.Doc.Parser.DescItem.item",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:802",
};

/// `nodeWithAntiquot "ul" `Lean.Doc.Parser.Block.ul` (`Syntax.lean:807`).
pub const UL_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "ul",
    kind: "Lean.Doc.Parser.Block.ul",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:807",
};

/// `nodeWithAntiquot "ol" `Lean.Doc.Parser.Block.ol` (`Syntax.lean:811`).
pub const OL_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "ol",
    kind: "Lean.Doc.Parser.Block.ol",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:811",
};

/// `nodeWithAntiquot "dl" `Lean.Doc.Parser.Block.dl` (`Syntax.lean:815`).
pub const DL_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "dl",
    kind: "Lean.Doc.Parser.Block.dl",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:815",
};

/// `nodeWithAntiquot "blockquote" `Lean.Doc.Parser.Block.blockquote` (`Syntax.lean:818`).
pub const BLOCKQUOTE_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "blockquote",
    kind: "Lean.Doc.Parser.Block.blockquote",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:818",
};

/// `nodeWithAntiquot "codeblock" `Lean.Doc.Parser.Block.codeblock` (`Syntax.lean:822`).
pub const CODEBLOCK_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "codeblock",
    kind: "Lean.Doc.Parser.Block.codeblock",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:822",
};

/// `nodeWithAntiquot "directive" `Lean.Doc.Parser.Block.directive` (`Syntax.lean:827`).
pub const DIRECTIVE_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "directive",
    kind: "Lean.Doc.Parser.Block.directive",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:827",
};

/// `nodeWithAntiquot "header" `Lean.Doc.Parser.Block.header` (`Syntax.lean:832`).
pub const HEADER_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "header",
    kind: "Lean.Doc.Parser.Block.header",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:832",
};

/// `nodeWithAntiquot "link_ref" `Lean.Doc.Parser.Block.link_ref` (`Syntax.lean:836`).
pub const LINK_REF_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "link_ref",
    kind: "Lean.Doc.Parser.Block.link_ref",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:836",
};

/// `nodeWithAntiquot "footnote_ref" `Lean.Doc.Parser.Block.footnote_ref` (`Syntax.lean:840`).
pub const FOOTNOTE_REF_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "footnote_ref",
    kind: "Lean.Doc.Parser.Block.footnote_ref",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:840",
};

/// `nodeWithAntiquot "metadata_block" `Lean.Doc.Parser.Block.metadata_block` (`Syntax.lean:844`).
pub const METADATA_BLOCK_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "metadata_block",
    kind: "Lean.Doc.Parser.Block.metadata_block",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:844",
};

/// `nodeWithAntiquot "command" `Lean.Doc.Parser.Block.command` (`Syntax.lean:848`).
pub const COMMAND_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "command",
    kind: "Lean.Doc.Parser.Block.command",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:848",
};
