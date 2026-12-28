//! What the driver knows of the constants an `attribute` command names, for the entries the
//! file's rule table notes ([`crate::frontend::rules::OwnRules::note_command`]).

use super::effects::Effects;
use super::*;
use crate::frontend::rules::AttrConsts;

impl Effects<'_> {
    /// `realizeGlobalConstNoOverloadWithInfo` and the file's own declarations, handed to `f`.
    pub(super) fn with_attr_consts<R>(
        &self,
        scope: &CommandScope,
        f: impl FnOnce(&AttrConsts<'_>) -> R,
    ) -> R {
        let decls = self.state.scopes.declarations();
        let resolve = |id: &Name| -> Option<Name> {
            let found = crate::env::resolve_global_name(
                decls,
                &scope.curr_namespace,
                &scope.open_decls,
                id,
            );
            match found.as_slice() {
                [(c, fields)] if fields.is_empty() => Some(c.clone()),
                _ => None,
            }
        };
        let is_own = |c: &Name| decls.contains(c) && !decls.imported.contains(c);
        f(&AttrConsts {
            resolve: &resolve,
            is_own: &is_own,
            module: &self.state.main_module,
        })
    }

    /// Whether the quotations of a command are data for the rules it adds (not under the
    /// planted fault `AttributesInQuotations`).
    pub(super) fn quotations_as_data(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.frontend.fault != Some(FrontendFault::AttributesInQuotations)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            true
        }
    }
}
