//! **Planted faults of the hand-written parsers** (W10, decision N2.6 of the native design).
//!
//! A family plants a fault without editing a shared file: its code asks
//! [`active`]`(family, fault)` with its own string ids, and its fault test
//! (`tests/native_<family>_faults.rs`, feature `instrument-faults`) switches the fault on with
//! `engine::faults::with_fault(EngineFault::Native { family, fault }, …)` and
//! replays the cases it must break. As for the engine's faults, [`active`] is the constant `false`
//! outside the unit tests and without the feature `instrument-faults`.
//!
//! The faults of step 0 (S0b):
//!
//! | family | fault | where | gate |
//! |---|---|---|---|
//! | `nested` | `shares-cache` | [`super::nested`]: the inner run is handed the outer state's cache (and gives it back) instead of a fresh one | G-CACHE-UNIT (`nested-cache-collision`; the script oracle case `script-cache-collision`) |
//! | `guard` | `removed` | [`super::guard::native_depth_guard`] runs its parser without counting the level | G-DEPTH (unit) |
//!
//! The faults of step S0c2:
//!
//! | family | fault | where | gate |
//! |---|---|---|---|
//! | `comment` | `message-swapped` | [`super::comment::comment_body_fn`]: the error of an unterminated documentation comment carries the tab message of the whitespace reader instead of `unterminated comment` | G-ORC (`tests/native_comment_faults.rs`: exactly the 40 cases of `comment/A0` whose answer of real Lean has a `commentBody` node over `missing`) |
//!
//! Step S0c2 also planted the fault of gate G-NOCHANGE, `crossref`/`stacks-tag-ported`
//! (`Mathlib.CrossRef.stacksTagNoAntiquot`, then `NotPorted`, behaving as if it were declared
//! `Ported` with a builder that needs no port; caught by the pass `fault_native_stacks_tag_ported`
//! of `tests/gold_context.rs`). The gate belonged to step 0 alone. The merge of the family
//! `crossref` (W10, 2026-12-08) ported `stacksTagNoAntiquot`, so the fault had no host any more:
//! by the orchestrator's decision it was removed with its tests (the fault, its native, the
//! special case of the function of a `NotPorted` native, the pass and its unit-size check), and
//! the per-merge gate G-BASE on the pass's table replaces the no-change pass.

//! The faults of the family `script` (step P1, merged 2026-12-08), declared in its own module:
//!
//! | family | fault | where | gate |
//! |---|---|---|---|
//! | `script` | `align-off-by-one` | [`super::script::script_fn::ALIGN_OFF_BY_ONE`]: `align` maps every position through an alignment entry after the first one byte further (`Superscript.lean:144-147`) | G-ORC (`tests/native_script_faults.rs`: `sc-sz-shrink21`, `sc-sz-shrink31`, `sc-sz-grow12`) |
//!
//! and its cases of the step-0 fault `nested` / `shares-cache` (G-CACHE-UNIT,
//! `tests/native_script_faults.rs`: the porter's `sc-port-cache-token-eoi`, `-eoi-ws` and seven
//! other collisions).
//!
//! The faults of the family `verso_quot` (steps Q1 and Q2, merged 2026-12-08), declared in its
//! own module (`native::verso_quot`, the `FAULT_*` constants; `Lean/DocString/Syntax.lean`):
//!
//! | family | fault | where | gate |
//! |---|---|---|---|
//! | `verso_quot` | `no-percents` | `metadataContentsLit`: `%%%` not added to the token table (`Syntax.lean:511-515`; the fault decision N7 requires) | G-ORC (`tests/native_verso_quot_faults.rs`, `no_percents`) |
//! | `verso_quot` | `atom-of-error-pos` | `atomOf`: the error reported where the scan stopped, not at the start (`:461-470`) | G-ORC (`tests/native_verso_quot_faults.rs`, `atom_of_error_pos`) |
//! | `verso_quot` | `char-run-one` | `charRun`: one character instead of a run (`:474-479`) | G-ORC (`tests/native_verso_quot_faults.rs`, `char_run_one`) |
//! | `verso_quot` | `bullet-no-plus` | `bulletAtom`: `+` refused (`:483-492`) | G-ORC (`tests/native_verso_quot_faults.rs`, `bullet_no_plus`) |
//! | `verso_quot` | `number-no-paren` | `numberAtom`: `)` refused after the digits (`:496-502`) | G-ORC (`tests/native_verso_quot_faults.rs`, `number_no_paren`) |
//! | `verso_quot` | `desc-not-atomic` | `descItemMarker`: `atomic` dropped (`:546-547`) | G-ORC (`tests/native_verso_quot_faults.rs`, `desc_not_atomic`) |
//! | `verso_quot` | `mdl-closer-length` | `matchingDelimiterLengths (helper)`: the message writes the closer's length (`:605-622`) | G-ORC (`tests/native_verso_quot_faults.rs`, `mdl_closer_length`) |
//! | `verso_quot` | `inline-code-no-antiquot` | `inlineCode`: the antiquotation of its `nodeWithAntiquot` dropped (`:629`) | G-ORC (`tests/native_verso_quot_faults.rs`, `inline_code_no_antiquot`) |
//! | `verso_quot` | `on-first-use-atomic` | `onFirstUse`: the parser wrapped in `atomic` (`:61-62`) | G-ORC (`tests/native_verso_quot_faults.rs`, `on_first_use_atomic`) |
//! | `verso_quot` | `inline-no-antiquot` | `inline`: `inlineQuot`'s `withAntiquotFn (mkAntiquot "inline" …)` dropped (`:645`) | G-ORC (`tests/native_verso_quot_faults.rs`, `inline_without_its_antiquotation`) |
//! | `verso_quot` | `block-no-antiquot` | `block`: `blockQuot`'s `withAntiquotFn (mkAntiquot "block" …)` dropped (`:791`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_without_its_antiquotation`) |
//! | `verso_quot` | `math-not-atomic` | `Inline.display_math / inline (`mathQuot`)`: `atomic` dropped around `displayMathQuot` | G-ORC (`tests/native_verso_quot_faults.rs`, `math_not_atomic`) |
//! | `verso_quot` | `text-no-antiquot` | `Inline.text`: the antiquotation of its `nodeWithAntiquot` dropped (`:649`) | G-ORC (`tests/native_verso_quot_faults.rs`, `inline_natives_without_their_antiquotation`) |
//! | `verso_quot` | `emph-no-antiquot` | `Inline.emph`: the antiquotation of its `nodeWithAntiquot` dropped (`:652`) | G-ORC (`tests/native_verso_quot_faults.rs`, `inline_natives_without_their_antiquotation`) |
//! | `verso_quot` | `bold-no-antiquot` | `Inline.bold`: the antiquotation of its `nodeWithAntiquot` dropped (`:656`) | G-ORC (`tests/native_verso_quot_faults.rs`, `inline_natives_without_their_antiquotation`) |
//! | `verso_quot` | `display-math-no-antiquot` | `Inline.display_math`: the antiquotation of its `nodeWithAntiquot` dropped (`:660`) | G-ORC (`tests/native_verso_quot_faults.rs`, `inline_natives_without_their_antiquotation`) |
//! | `verso_quot` | `inline-math-no-antiquot` | `Inline.inline_math`: the antiquotation of its `nodeWithAntiquot` dropped (`:664`) | G-ORC (`tests/native_verso_quot_faults.rs`, `inline_natives_without_their_antiquotation`) |
//! | `verso_quot` | `link-no-antiquot` | `Inline.link`: the antiquotation of its `nodeWithAntiquot` dropped (`:671`) | G-ORC (`tests/native_verso_quot_faults.rs`, `inline_natives_without_their_antiquotation`) |
//! | `verso_quot` | `image-no-antiquot` | `Inline.image`: the antiquotation of its `nodeWithAntiquot` dropped (`:675`) | G-ORC (`tests/native_verso_quot_faults.rs`, `inline_natives_without_their_antiquotation`) |
//! | `verso_quot` | `footnote-no-antiquot` | `Inline.footnote`: the antiquotation of its `nodeWithAntiquot` dropped (`:679`) | G-ORC (`tests/native_verso_quot_faults.rs`, `inline_natives_without_their_antiquotation`) |
//! | `verso_quot` | `linebreak-no-antiquot` | `Inline.linebreak`: the antiquotation of its `nodeWithAntiquot` dropped (`:683`) | G-ORC (`tests/native_verso_quot_faults.rs`, `inline_natives_without_their_antiquotation`) |
//! | `verso_quot` | `role-no-antiquot` | `Inline.role`: the antiquotation of its `nodeWithAntiquot` dropped (`:686`) | G-ORC (`tests/native_verso_quot_faults.rs`, `inline_natives_without_their_antiquotation`) |
//! | `verso_quot` | `para-no-antiquot` | `Block.para`: the antiquotation of its `nodeWithAntiquot` dropped (`:795`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//! | `verso_quot` | `list-item-no-antiquot` | `ListItem.item`: the antiquotation of its `nodeWithAntiquot` dropped (`:798`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//! | `verso_quot` | `desc-item-no-antiquot` | `DescItem.item`: the antiquotation of its `nodeWithAntiquot` dropped (`:802`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//! | `verso_quot` | `ul-no-antiquot` | `Block.ul`: the antiquotation of its `nodeWithAntiquot` dropped (`:807`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//! | `verso_quot` | `ol-no-antiquot` | `Block.ol`: the antiquotation of its `nodeWithAntiquot` dropped (`:811`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//! | `verso_quot` | `dl-no-antiquot` | `Block.dl`: the antiquotation of its `nodeWithAntiquot` dropped (`:815`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//! | `verso_quot` | `blockquote-no-antiquot` | `Block.blockquote`: the antiquotation of its `nodeWithAntiquot` dropped (`:818`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//! | `verso_quot` | `codeblock-no-antiquot` | `Block.codeblock`: the antiquotation of its `nodeWithAntiquot` dropped (`:822`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//! | `verso_quot` | `directive-no-antiquot` | `Block.directive`: the antiquotation of its `nodeWithAntiquot` dropped (`:827`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//! | `verso_quot` | `header-no-antiquot` | `Block.header`: the antiquotation of its `nodeWithAntiquot` dropped (`:832`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//! | `verso_quot` | `link-ref-no-antiquot` | `Block.link_ref`: the antiquotation of its `nodeWithAntiquot` dropped (`:836`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//! | `verso_quot` | `footnote-ref-no-antiquot` | `Block.footnote_ref`: the antiquotation of its `nodeWithAntiquot` dropped (`:840`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//! | `verso_quot` | `metadata-block-no-antiquot` | `Block.metadata_block`: the antiquotation of its `nodeWithAntiquot` dropped (`:844`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//! | `verso_quot` | `command-no-antiquot` | `Block.command`: the antiquotation of its `nodeWithAntiquot` dropped (`:848`) | G-ORC (`tests/native_verso_quot_faults.rs`, `block_natives_without_their_antiquotation`) |
//!
//! The faults of the family `verso` (track T-verso, steps V1a-V5, merged 2026-12-08), declared
//! in its own modules (`native::verso::<module>`, the `FAULT_*` constants;
//! `Lean/DocString/Parser.lean`, `Lean/Parser/Term.lean:61-120`); the fault `stub-fails` of step
//! V2 went with the last stub in step V5. Besides them its G-DEPTH (unit) tests switch the
//! step-0 fault `guard` / `removed` (`tests/native/verso/faults_v3b.rs`, `faults_v4.rs`):
//!
//! | family | fault | where | gate |
//! |---|---|---|---|
//! | `verso` | `no-space-accepts-space` | `args` (`FAULT_NO_SPACE_ACCEPTS_SPACE`): `argFn.noSpace` accepts a space after the sign. | G-ORC (`tests/native/verso/faults_v3b.rs`, `no_space_accepts_space`) |
//! | `verso` | `parens-ignore-close-paren` | `args` (`FAULT_PARENS_IGNORE_CLOSE_PAREN`): `argFn.withParens` does not stop its recovery at `)`. | G-ORC (`tests/native/verso/faults_v3b.rs`, `parens_ignore_close_paren`) |
//! | `verso` | `guard-same-line-off` | `args` (`FAULT_GUARD_SAME_LINE_OFF`): `guardSameLine` never fails. | G-ORC (`tests/native/verso/faults_v3b.rs`, `guard_same_line_off`) |
//! | `verso` | `args-no-trailing-sep` | `args` (`FAULT_ARGS_NO_TRAILING_SEP`): `argsFn` with `allowTrailingSep := false` (spaces after the last argument then require one more argument). | G-ORC (`tests/native/verso/faults_v3b.rs`, `args_no_trailing_sep`) |
//! | `verso` | `ref-name-tab` | `args` (`FAULT_REF_NAME_TAB`): `refNameFn` accepts a tab. | G-ORC (`tests/native/verso/faults_v3b.rs`, `ref_name_tab`) |
//! | `verso` | `named-eats-any-ws` | `args` (`FAULT_NAMED_EATS_ANY_WS`): `argFn.potentiallyNamed` eats all whitespace before `:=` (tabs and newlines). | G-ORC (`tests/native/verso/faults_v3b.rs`, `named_eats_any_ws`) |
//! | `verso` | `dedent-off-by-one` | `blocks` (`FAULT_DEDENT_OFF_BY_ONE`): `skip_until_dedent` requires one column more than `indent`. | G-ORC (`tests/native/verso/faults_v4.rs`, `dedent_off_by_one`) |
//! | `verso` | `unindent-no-skip` | `blocks` (`FAULT_UNINDENT_NO_SKIP`): `recover_unindent` runs `finish` without skipping the indented lines. | G-ORC (`tests/native/verso/faults_v4.rs`, `unindent_no_skip`) |
//! | `verso` | `marker-no-lookahead` | `blocks` (`FAULT_MARKER_NO_LOOKAHEAD`): `listItemFn.marker` does not look for the space or newline after the marker. | G-ORC (`tests/native/verso/faults_v4.rs`, `marker_no_lookahead`) |
//! | `verso` | `desc-body-no-recover` | `blocks` (`FAULT_DESC_BODY_NO_RECOVER`): `descItemFn` runs its body without `recoverSkip`. | G-ORC (`tests/native/verso/faults_v4.rs`, `desc_body_no_recover`) |
//! | `verso` | `colon-no-space` | `blocks` (`FAULT_COLON_NO_SPACE`): `descItemFn.colon` does not look for the space after the colon. | G-ORC (`tests/native/verso/faults_v4.rs`, `colon_no_space`) |
//! | `verso` | `quote-no-fallback` | `blocks` (`FAULT_QUOTE_NO_FALLBACK`): `blockquoteFn` leaves out its final `wsFallback`. | G-ORC (`tests/native/verso/faults_v4.rs`, `quote_no_fallback`) |
//! | `verso` | `ul-no-position` | `blocks` (`FAULT_UL_NO_POSITION`): `unorderedListFn` runs its items without `withPositionHere`. | G-ORC (`tests/native/verso/faults_v4.rs`, `ul_no_position`) |
//! | `verso` | `ol-no-position` | `blocks` (`FAULT_OL_NO_POSITION`): `orderedListFn` runs its items without `withPositionHere`. | G-ORC (`tests/native/verso/faults_v4.rs`, `ol_no_position`) |
//! | `verso` | `dl-no-space` | `blocks` (`FAULT_DL_NO_SPACE`): `definitionListFn`'s lookahead accepts a colon without the space after it. | G-ORC (`tests/native/verso/faults_v4.rs`, `dl_no_space`) |
//! | `verso` | `code-from-width-three` | `code_directive` (`FAULT_CODE_FROM_WIDTH_THREE`): `codeFrom` stops a code line at a run of three backticks whatever the fence's width. | G-ORC (`tests/native/verso/faults_v4.rs`, `code_from_width_three`) |
//! | `verso` | `close-fence-extra-ok` | `code_directive` (`FAULT_CLOSE_FENCE_EXTRA_OK`): `closeFence` accepts a closer followed by another backtick. | G-ORC (`tests/native/verso/faults_v4.rs`, `close_fence_extra_ok`) |
//! | `verso` | `blank-no-eat-indent` | `code_directive` (`FAULT_BLANK_NO_EAT_INDENT`): `blankCodeLine` keeps no indentation of the next line in its token. | G-ORC (`tests/native/verso/faults_v4.rs`, `blank_no_eat_indent`) |
//! | `verso` | `code-no-unindent` | `code_directive` (`FAULT_CODE_NO_UNINDENT`): `codeBlockFn` recovers its body without `recoverUnindent` (the error stands). | G-ORC (`tests/native/verso/faults_v4.rs`, `code_no_unindent`) |
//! | `verso` | `guard-le` | `code_directive` (`FAULT_GUARD_LE`): `guardOpenerSize` accepts a delimiter as long as `maxDirective`. | G-ORC (`tests/native/verso/faults_v4.rs`, `guard_le`) |
//! | `verso` | `close-delim-no-indent` | `code_directive` (`FAULT_CLOSE_DELIM_NO_INDENT`): `closeDelimiter` leaves out its `checkIndentEq` (a closer at another column closes the directive). (A first fault, accepting a closer followed by another colon, turned out invisible: `bolThen` reports every failure of the closer as its description at the position where the closer stopped, and the next check, `lineEnd`, fails there too.) | G-ORC (`tests/native/verso/faults_v4.rs`, `close_delim_no_indent`) |
//! | `verso` | `directive-max-not-set` | `code_directive` (`FAULT_DIRECTIVE_MAX_NOT_SET`): `directiveFn` does not lower `maxDirective` for its contents. | G-ORC (`tests/native/verso/faults_v4.rs`, `directive_max_not_set`) |
//! | `verso` | `delimiter-missing-runs` | `code_directive` (`FAULT_DELIMITER_MISSING_RUNS`): `withDelimiter`'s `missing` arm runs `p` instead of pushing `missing`. | G-ORC (`tests/native/verso/faults_v4.rs`, `delimiter_missing_runs`) |
//! | `verso` | `percents-no-token` | `commands` (`FAULT_PERCENTS_NO_TOKEN`): `with_percents` runs its parser without `%%%` in the token table. | G-ORC (`tests/native/verso/faults_v5.rs`, `percents_no_token`) |
//! | `verso` | `command-no-restore` | `commands` (`FAULT_COMMAND_NO_RESTORE`): `block_command_fn` keeps the position of the error (no `restorePosOnErr`). | G-ORC (`tests/native/verso/faults_v5.rs`, `command_no_restore`) |
//! | `verso` | `bracketed-caret-ok` | `commands` (`FAULT_BRACKETED_CARET_OK`): `bracketed_name` accepts a `^` after the bracket. | G-ORC (`tests/native/verso/faults_v5.rs`, `bracketed_caret_ok`) |
//! | `verso` | `url-keeps-spaces` | `commands` (`FAULT_URL_KEEPS_SPACES`): `url_fn` keeps the spaces at the end of the line in the token. | G-ORC (`tests/native/verso/faults_v5.rs`, `url_keeps_spaces`) |
//! | `verso` | `link-ref-misplaced-ok` | `commands` (`FAULT_LINK_REF_MISPLACED_OK`): `link_ref_at_line_start` succeeds where the definition is misplaced. | G-ORC (`tests/native/verso/faults_v5.rs`, `link_ref_misplaced_ok`) |
//! | `verso` | `footnote-no-opener-check` | `commands` (`FAULT_FOOTNOTE_NO_OPENER_CHECK`): `footnote_ref_fn` drops `notFollowedByFn blockOpenerFn`. | G-ORC (`tests/native/verso/faults_v5.rs`, `footnote_no_opener_check`) |
//! | `verso` | `meta-any-column` | `commands` (`FAULT_META_ANY_COLUMN`): `metadata_at_base_column` accepts any column. | G-ORC (`tests/native/verso/faults_v5.rs`, `meta_any_column`) |
//! | `verso` | `meta-closer-no-eoi` | `commands` (`FAULT_META_CLOSER_NO_EOI`): `metadata_closer` has no `eoiFn` alternative after the closing `%%%`. | G-ORC (`tests/native/verso/faults_v5.rs`, `meta_closer_no_eoi`) |
//! | `verso` | `meta-misplaced-ok` | `commands` (`FAULT_META_MISPLACED_OK`): `metadata_at_line_start` succeeds where the opener is misplaced. | G-ORC (`tests/native/verso/faults_v5.rs`, `meta_misplaced_ok`) |
//! | `verso` | `linebreak-no-node` | `contexts` (`FAULT_LINEBREAK_NO_NODE`): `linebreak_fn` builds no `Inline.linebreak` node. | G-ORC (`tests/native_verso_faults.rs`, `linebreak_no_node`) |
//! | `verso` | `not-in-link-no-missing` | `contexts` (`FAULT_NOT_IN_LINK_NO_MISSING`): `not_in_link` pushes no `missing` with its error. | G-ORC (`tests/native_verso_faults.rs`, `not_in_link_no_missing`) |
//! | `verso` | `nou-eoi-expects-msg` | `contexts` (`FAULT_NOU_EOI_EXPECTS_MSG`): `newline_or_unexpected` gives its message as the expected list of the end-of-input error. | G-ORC (`tests/native_verso_faults.rs`, `nou_eoi_expects_msg`) |
//! | `verso` | `btw-ignores-record` | `contexts` (`FAULT_BTW_IGNORES_RECORD`): `block_trailing_ws` ignores `recordTrailing`. | G-ORC (`tests/native_verso_faults.rs`, `btw_ignores_record`) |
//! | `verso` | `bsf-always` | `contexts` (`FAULT_BSF_ALWAYS`): `block_sep_fallback` runs its fallback without a recovered error. | G-ORC (`tests/native_verso_faults.rs`, `bsf_always`) |
//! | `verso` | `at-doc-start-strict` | `doc_start` (`FAULT_AT_DOC_START_STRICT`): `at_doc_start` requires a column strictly before `docStartPosition`'s. | G-ORC (`tests/native_verso_faults.rs`, `at_doc_start_strict`) |
//! | `verso` | `at-bol-tab-is-space` | `doc_start` (`FAULT_AT_BOL_TAB_IS_SPACE`): `at_bol_at` takes a tab before the position as a space. | G-ORC (`tests/native_verso_faults.rs`, `at_bol_tab_is_space`) |
//! | `verso` | `bol-then-keeps-p-error` | `doc_start` (`FAULT_BOL_THEN_KEEPS_P_ERROR`): `bol_then` keeps `p`'s error instead of replacing it by `description`. | G-ORC (`tests/native_verso_faults.rs`, `bol_then_keeps_p_error`) |
//! | `verso` | `set-start-leading-dropped` | `doc_start` (`FAULT_SET_START_LEADING_DROPPED`): `set_start_leading` returns the syntax unchanged (gate G-ORC, the fault the design names for Verso: "`setStartLeading` dropped"). | G-ORC (`tests/native_verso_faults.rs`, `set_start_leading_dropped_av2`; `tests/native_verso_faults.rs`, `set_start_leading_dropped_av1c`) |
//! | `verso` | `min-content-first-line` | `doc_start` (`FAULT_MIN_CONTENT_FIRST_LINE`): `min_content_indent` counts the first line too. | G-ORC (`tests/native_verso_faults.rs`, `min_content_first_line`) |
//! | `verso` | `early-stop-outer-state` | `document` (`FAULT_EARLY_STOP_OUTER_STATE`): Planted fault (named by the design, N7 G-ORC): `early_stop_error_fn` reruns `blockFn` on the outer state instead of a fresh one (its stack, its recovered errors, its position move). | G-ORC (`tests/native_verso_faults.rs`, `early_stop_outer_state`) |
//! | `verso` | `early-stop-ignores-recovered` | `document` (`FAULT_EARLY_STOP_IGNORES_RECOVERED`): `verso_comment_body_fn` keeps the document's recovered errors instead of Planted fault (step V3a, deferred from V2): `early_stop_error_fn` sets the error even when a recovered error is at its position. | G-ORC (`tests/native/verso/faults_v3a.rs`, `early_stop_ignores_recovered`) |
//! | `verso` | `vcb-keeps-doc-errors` | `document` (`FAULT_VCB_KEEPS_DOC_ERRORS`): restoring the initial ones. | G-ORC (`tests/native_verso_faults.rs`, `vcb_keeps_doc_errors`) |
//! | `verso` | `no-tabs-silent` | `document` (`FAULT_NO_TABS_SILENT`): `block_fn`'s `noTabs` records no recovered error for the tab. | G-ORC (`tests/native_verso_faults.rs`, `no_tabs_silent`) |
//! | `verso` | `unterminated-no-missing` | `errors` (`FAULT_UNTERMINATED_NO_MISSING`): `unterminated_at_end` pushes no `missing`. | G-ORC (`tests/native_verso_faults.rs`, `unterminated_no_missing`) |
//! | `verso` | `describe-newline-quoted` | `helpers` (`FAULT_DESCRIBE_NEWLINE`): `describe_char` quotes a newline instead of naming it. | G-ORC (`tests/native_verso_faults.rs`, `describe_newline_quoted`) |
//! | `verso` | `at-least-no-restore` | `helpers` (`FAULT_AT_LEAST_NO_RESTORE`): `at_least_aux` keeps a failure without progress at `n = 0` instead of restoring the state. | G-ORC (`tests/native_verso_faults.rs`, `at_least_no_restore`) |
//! | `verso` | `atomic-prime-keeps-stack` | `helpers` (`FAULT_ATOMIC_PRIME_KEEPS_STACK`): `atomic_fn_prime` keeps the stack of the failed parser. | G-ORC (`tests/native_verso_faults.rs`, `atomic_prime_keeps_stack`) |
//! | `verso` | `ws-fallback-no-extend` | `helpers` (`FAULT_WS_FALLBACK_NO_EXTEND`): `ws_fallback` records nothing (no trailing extended). | G-ORC (`tests/native_verso_faults.rs`, `ws_fallback_no_extend`) |
//! | `verso` | `consumed-line-end-any-pos` | `helpers` (`FAULT_CONSUMED_ANY_POS`): `consumed_line_end` does not require the trailing whitespace to end at the current position. | G-ORC (`tests/native_verso_faults.rs`, `consumed_line_end_any_pos`) |
//! | `verso` | `doc-end-unicode-ws` | `helpers` (`FAULT_DOC_END_UNICODE_WS`): `doc_end_ws` takes Unicode whitespace (Rust's `char::is_whitespace`) for Lean's `Char.isWhitespace`. | G-ORC (`tests/native_verso_faults.rs`, `doc_end_unicode_ws`) |
//! | `verso` | `ignore-no-shrink` | `helpers` (`FAULT_IGNORE_NO_SHRINK`): `ignore_fn` keeps what `p` pushed. | G-ORC (`tests/native_verso_faults.rs`, `ignore_no_shrink`) |
//! | `verso` | `code-boundary-no-drop-last` | `helpers` (`FAULT_CODE_BOUNDARY_NO_DROP_LAST`): `code_boundary_spaces_to_ws` leaves the last line's closing space as content. | G-ORC (`tests/native_verso_faults.rs`, `code_boundary_no_drop_last`) |
//! | `verso` | `no-space-before-unicode` | `inline` (`FAULT_NO_SPACE_BEFORE_UNICODE`): `emphLike.noSpaceBefore` counts every Unicode space as a space (Lean's `Char.isWhitespace` is ASCII only). | G-ORC (`tests/native/verso/faults_v3a.rs`, `no_space_before_unicode`) |
//! | `verso` | `emph-depth-not-set` | `inline` (`FAULT_EMPH_DEPTH_NOT_SET`): the content of an emphasis or bold text keeps the outer depth (the `setter` of `emphLike` not applied). | G-ORC (`tests/native/verso/faults_v3a.rs`, `emph_depth_not_set`) |
//! | `verso` | `closing-backticks-longer` | `inline` (`FAULT_CLOSING_BACKTICKS_LONGER`): `codeFn.closingBackticks` without its `notFollowedByFn` (a longer run closes). | G-ORC (`tests/native/verso/faults_v3a.rs`, `closing_backticks_longer`) |
//! | `verso` | `rest-of-line-no-restore` | `inline` (`FAULT_REST_OF_LINE_NO_RESTORE`): `codeFn.restOfLine` without the restore of the state before the content. | G-ORC (`tests/native/verso/faults_v3a.rs`, `rest_of_line_no_restore`) |
//! | `verso` | `math-marker-no-node` | `inline` (`FAULT_MATH_MARKER_NO_NODE`): `mathFn`'s inline alternative without the node `inlineMathMarker`. | G-ORC (`tests/native/verso/faults_v3a.rs`, `math_marker_no_node`) |
//! | `verso` | `blank-line-continues` | `lines` (`FAULT_BLANK_LINE_CONTINUES`): `line_continues` takes a blank line as a continuation. | G-ORC (`tests/native_verso_faults.rs`, `blank_line_continues`) |
//! | `verso` | `val-no-node-on-error` | `lines` (`FAULT_VAL_NO_NODE_ON_ERROR`): `val_fn` builds no `ArgVal.str` node over a failed string. | G-ORC (`tests/native_verso_faults.rs`, `val_no_node_on_error`) |
//! | `verso` | `non-empty-line-not-atomic` | `lines` (`FAULT_NON_EMPTY_LINE_NOT_ATOMIC`): `skipBlock.nonEmptyLine` without its `atomicFn'`. | G-ORC (`tests/native_verso_faults.rs`, `non_empty_line_not_atomic`) |
//! | `verso` | `link-content-not-in-link` | `links` (`FAULT_LINK_CONTENT_NOT_IN_LINK`): the content of a link is read with `inLink := false`. | G-ORC (`tests/native/verso/faults_v3b.rs`, `link_content_not_in_link`) |
//! | `verso` | `target-keeps-expected` | `links` (`FAULT_TARGET_KEEPS_EXPECTED`): `linkTargetFn` keeps the error of `ref <\|> url` (no rewrite of `expected`). | G-ORC (`tests/native/verso/faults_v3b.rs`, `target_keeps_expected`) |
//! | `verso` | `image-alt-crosses-newline` | `links` (`FAULT_IMAGE_ALT_CROSSES_NEWLINE`): the alt text of an image runs over a newline (stops only at `]`). | G-ORC (`tests/native/verso/faults_v3b.rs`, `image_alt_crosses_newline`) |
//! | `verso` | `footnote-eol-recovery` | `links` (`FAULT_FOOTNOTE_EOL_RECOVERY`): `footnoteFn` recovers with `recoverEolAtErrPos` (the newline not consumed). | G-ORC (`tests/native/verso/faults_v3b.rs`, `footnote_eol_recovery`) |
//! | `verso` | `role-closer-no-atom` | `links` (`FAULT_ROLE_CLOSER_NO_ATOM`): the closing brace of a role is consumed without its atom. | G-ORC (`tests/native/verso/faults_v3b.rs`, `role_closer_no_atom`) |
//! | `verso` | `no-content-two` | `links` (`FAULT_NO_CONTENT_TWO`): `roleFn.noContent` pushes two null nodes instead of three. | G-ORC (`tests/native/verso/faults_v3b.rs`, `no_content_two`) |
//! | `verso` | `ulm-no-space-shrinks` | `list_lookahead` (`FAULT_ULM_NO_SPACE_SHRINKS`): `lookahead_unordered_list_marker` shrinks the stack when no space follows the marker (Lean resets only the position there). | G-ORC (`tests/native_verso_faults.rs`, `ulm_no_space_shrinks`) |
//! | `verso` | `olm-bad-char-at-char` | `list_lookahead` (`FAULT_OLM_BAD_CHAR_AT_CHAR`): `lookahead_ordered_list_marker` reports a bad character after the digits at that character instead of at the start. | G-ORC (`tests/native_verso_faults.rs`, `olm_bad_char_at_char`) |
//! | `verso` | `block-start-no-paren` | `markers` (`FAULT_BLOCK_START_NO_PAREN`): `at_block_start` does not take a `)` after the digits. | G-ORC (`tests/native_verso_faults.rs`, `block_start_no_paren`) |
//! | `verso` | `str-fn-error-at-mismatch` | `markers` (`FAULT_STR_FN_ERROR_AT_MISMATCH`): `str_fn` reports its error where the mismatch is, not at its start. | G-ORC (`tests/native_verso_faults.rs`, `str_fn_error_at_mismatch`) |
//! | `verso` | `bang-error-at-bracket` | `markers` (`FAULT_BANG_ERROR_AT_BRACKET`): `inline_text_char_fn` reports `![` at the bracket instead of at `!`. | G-ORC (`tests/native_verso_faults.rs`, `bang_error_at_bracket`) |
//! | `verso` | `marker-no-node` | `markers` (`FAULT_MARKER_NO_NODE`): the list markers build no `listMarker` node. | G-ORC (`tests/native_verso_faults.rs`, `marker_no_node`) |
//! | `verso` | `opener-no-space` | `markers` (`FAULT_OPENER_NO_SPACE`): `block_opener_fn` takes an unordered list marker without the space after it. | G-ORC (`tests/native_verso_faults.rs`, `opener_no_space`) |
//! | `verso` | `text-line-no-restore` | `paragraph` (`FAULT_TEXT_LINE_NO_RESTORE`): `text_line_fn` with `recordTrailing` does not restore after a later inline that fails without consuming. | G-ORC (`tests/native_verso_faults.rs`, `text_line_no_restore`) |
//! | `verso` | `para-no-guard` | `paragraph` (`FAULT_PARA_NO_GUARD`): `para_fn` accepts a paragraph of blank inlines (`guardContent` skipped). | G-ORC (`tests/native_verso_faults.rs`, `para_no_guard`) |
//! | `verso` | `header-keeps-marker` | `paragraph` (`FAULT_HEADER_KEEPS_MARKER`): `header_fn`'s `checkNonIndented` keeps the marker on the stack. | G-ORC (`tests/native_verso_faults.rs`, `header_keeps_marker`) |
//! | `verso` | `column-bytes` | `position` (`FAULT_COLUMN_BYTES`): `current_column` counts bytes from the start of the line instead of code points. | G-ORC (`tests/native_verso_faults.rs`, `column_bytes`) |
//! | `verso` | `check-indent-ge-strict` | `position` (`FAULT_CHECK_INDENT_GE_STRICT`): `check_indent_ge` requires a column greater than the saved one. | G-ORC (`tests/native_verso_faults.rs`, `check_indent_ge_strict`) |
//! | `verso` | `after-marker-saves-after-ws` | `position` (`FAULT_AFTER_MARKER_SAVES_AFTER_WS`): `after_marker` saves the position after the marker's whitespace instead of right after the marker. | G-ORC (`tests/native_verso_faults.rs`, `after_marker_saves_after_ws`) |
//! | `verso` | `recover-at-recovery-pos` | `recovery` (`FAULT_RECOVER_AT_RECOVERY_POS`): `recover_pending_error` records the error where the recovery stopped instead of where it occurred. | G-ORC (`tests/native/verso/faults_v3a.rs`, `recover_at_recovery_pos`) |
//! | `verso` | `close-ref-newline-cuts` | `recovery` (`FAULT_CLOSE_REF_NEWLINE_CUTS`): `close_ref_name_with` treats a newline as a character that cuts a name short. | G-ORC (`tests/native/verso/faults_v3a.rs`, `close_ref_newline_cuts`) |
//! | `verso` | `non-space-keeps-stack` | `recovery` (`FAULT_NON_SPACE_KEEPS_STACK`): `recover_non_space_at_err_pos` keeps what `p` pushed. | G-ORC (`tests/native/verso/faults_v3a.rs`, `non_space_keeps_stack`) |
//! | `verso` | `here-with-keeps-pos` | `recovery` (`FAULT_HERE_WITH_KEEPS_POS`): `recover_here_with` keeps the position where `p` stopped. | G-ORC (`tests/native/verso/faults_v3a.rs`, `here_with_keeps_pos`) |

#[cfg(any(test, feature = "instrument-faults"))]
use crate::engine::faults::EngineFault;

/// Whether the native fault `fault` of `family` is switched on for this thread.
#[cfg(any(test, feature = "instrument-faults"))]
pub fn active(family: &'static str, fault: &'static str) -> bool {
    crate::engine::faults::active(&EngineFault::Native { family, fault })
}

/// Whether the native fault `fault` of `family` is switched on: never, without the unit tests
/// and `instrument-faults`.
#[cfg(not(any(test, feature = "instrument-faults")))]
#[inline(always)]
pub fn active(_family: &'static str, _fault: &'static str) -> bool {
    false
}

/// The family of the faults of the nested-run helpers ([`super::nested`]).
pub const NESTED: &str = "nested";
/// The fault of [`super::nested`]: the inner run shares the outer state's cache.
pub const SHARES_CACHE: &str = "shares-cache";
/// The family of the fault of the native depth guard ([`super::guard`]).
pub const GUARD: &str = "guard";
/// The fault of [`super::guard::native_depth_guard`]: the guard is removed (the level is not
/// counted and the limit never checked).
pub const REMOVED: &str = "removed";

/// The family `comment` ([`super::comment`]).
pub const COMMENT: &str = "comment";
/// The fault of [`super::comment::comment_body_fn`] (gate G-ORC of the comment family): one
/// message string swapped. The error of a documentation comment without its closing delimiter
/// is reported with the whitespace reader's tab message instead of `unterminated comment`.
pub const MESSAGE_SWAPPED: &str = "message-swapped";
/// The family `crossref` ([`super::crossref`]): the first part of its planted faults' ids
/// (`tests/native_crossref_faults.rs`).
pub const CROSSREF: &str = "crossref";
