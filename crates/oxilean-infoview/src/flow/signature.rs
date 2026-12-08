//! The header of a declaration as elaborated (D-d): the parameter types from their binder
//! records, the result type from the record of the type written after the colon.

use super::analyse::{bytes_of, params, Parts};
use super::build::record_of;
use super::records::{Bytes, Records};
use crate::dag::faults::{self, AnalysisFault};
use crate::protocol::{Diagnostic, ElaboratedBinder, ElaboratedSignature};
use oxilean_elab::infer::contains_mvar_approx;
use oxilean_elab::info_tree::InfoData;
use oxilean_parse::PositionMap;

/// The elaborated header of a declaration with parts `p` and header range `head` (`None` for a
/// command without parameters and type).
pub fn elaborated(
    records: &Records<'_>,
    map: &PositionMap,
    head: Bytes,
    p: &Parts<'_>,
    errors: &[(Bytes, Diagnostic)],
) -> Option<ElaboratedSignature> {
    let found = header(records, map, head, p, errors);
    if faults::active(AnalysisFault::SignatureIgnoresStops)
        && matches!(found, Some(ElaboratedSignature::NotElaborated { .. }))
    {
        return Some(ElaboratedSignature::Elaborated {
            binders: Vec::new(),
            ty: None,
        });
    }
    found
}

fn header(
    records: &Records<'_>,
    map: &PositionMap,
    head: Bytes,
    p: &Parts<'_>,
    errors: &[(Bytes, Diagnostic)],
) -> Option<ElaboratedSignature> {
    if p.binders.is_empty() && p.ty.is_none() {
        return None;
    }
    let text = map.text();
    let first_error = || {
        errors
            .first()
            .map(|(_, d)| d.message.clone())
            .unwrap_or_else(|| "the elaborator did not reach the header".to_string())
    };
    // The header ends with the written type.
    let header_end = p.ty.map_or(head.1, |t| bytes_of(map, t).1);
    if let Some(cause) = records.not_elaborated_in((head.0, header_end)) {
        return Some(ElaboratedSignature::NotElaborated { cause });
    }
    let ps = params(records, head, p.binders);
    if ps.len() < p.binders.len() {
        return Some(ElaboratedSignature::NotElaborated {
            cause: first_error(),
        });
    }
    let mut binders = Vec::new();
    for param in ps {
        match param.ty {
            Some(ty) => binders.push(ElaboratedBinder {
                name: param.name,
                ty,
            }),
            None => {
                return Some(ElaboratedSignature::NotElaborated {
                    cause: format!(
                        "the type of `{}` was not elaborated (unknown or an unsolved metavariable)",
                        param.name
                    ),
                })
            }
        }
    }
    let ty = match p.ty {
        None => None,
        Some(t) => match record_of(records, text, bytes_of(map, t)).map(|i| &i.data) {
            Some(InfoData::TermInfo(data)) if !contains_mvar_approx(&data.expr) => {
                match data.text.as_ref().and_then(|x| x.expr.clone()) {
                    Some(s) => Some(s),
                    None => {
                        return Some(ElaboratedSignature::NotElaborated {
                            cause: "the type was elaborated but not printed".to_string(),
                        })
                    }
                }
            }
            Some(InfoData::TermInfo(_)) => {
                return Some(ElaboratedSignature::NotElaborated {
                    cause: "the type holds an unsolved metavariable".to_string(),
                })
            }
            Some(InfoData::NotElaborated(n)) => {
                return Some(ElaboratedSignature::NotElaborated {
                    cause: n.cause.clone(),
                })
            }
            _ => {
                return Some(ElaboratedSignature::NotElaborated {
                    cause: first_error(),
                })
            }
        },
    };
    Some(ElaboratedSignature::Elaborated { binders, ty })
}
