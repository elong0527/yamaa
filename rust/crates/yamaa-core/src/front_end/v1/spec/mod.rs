//! The 1.0 front end for specifications (#3030 P1-5, D30). The layers are
//! composed with their `clear` lists (P1-3, P1-4), pruned and ordered on
//! lowering (LAYER-11, LAYER-13).
//!
//! - a bare name is a reference and quoted text a literal (D18, D31);
//! - the approved rename table (D58) lowers with `closed` (P-ORD-2) and
//!   `origins` (P-ORIGIN-1);
//! - an input's `key` lowers as declared (D23, D63), as does `model` (SUB-3,
//!   SUB-23), a dataset's `standard` (DEFINE-6), a column's several origins
//!   (SUB-19) and a value-level comparator (SUB-12).
//!
//! Every node carries the position of the deepest node its layer wrote
//! (P-ISSUE-1), and paths render in the 1.0 notation (P-CLR-2).

pub mod checks;

use crate::schema::Document;

pub use crate::front_end::lowering::{Lowered, Positions};

/// Without positions every span is [`crate::ast::Span::UNKNOWN`].
pub fn lower(resolved: &Document, positions: Option<&Positions>) -> Lowered {
    crate::front_end::lowering::lower_specification(resolved, positions)
}
