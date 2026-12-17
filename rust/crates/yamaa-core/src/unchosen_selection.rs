//! A source selection over a row's base records that chose nothing
//! (LOOKUP-10).
//!
//! Whether a row is built from more than one record is a property of the
//! data and the declared keys, so only a run can tell that the selection
//! never decided between two readings. A successful run reports each such
//! selection as one violated `warning` check of the run report; it fails
//! nothing and changes no value.

use crate::numeric_lifecycle::{HandlerCount, HandlerKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseSelection {
    pub path: String,
    pub identifier: String,
}

impl BaseSelection {
    /// Its `multiple_matches` count, which counts each row where it decided
    /// between two readings (COLUMN-14), stayed zero. A site the run did not
    /// register reports nothing.
    fn unchosen(&self, counts: &[HandlerCount]) -> bool {
        let site = format!("{}.{}", self.path, HandlerKind::MultipleMatches.name());
        counts
            .iter()
            .find(|count| count.handler == HandlerKind::MultipleMatches && count.spec_path == site)
            .is_some_and(|count| count.count == 0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnchosenSelection {
    pub path: String,
    pub identifier: String,
}

impl UnchosenSelection {
    pub fn of(selections: &[BaseSelection], counts: &[HandlerCount]) -> Vec<Self> {
        let mut unchosen = selections
            .iter()
            .filter(|selection| selection.unchosen(counts))
            .map(|selection| Self {
                path: format!("{}.keep", selection.path),
                identifier: selection.identifier.clone(),
            })
            .collect::<Vec<_>>();
        unchosen.sort_by(|left, right| left.path.cmp(&right.path));
        unchosen.dedup();
        unchosen
    }

    /// A run raises it as no issue (LOOKUP-10).
    pub fn diagnostic(&self) -> crate::diagnostic::Diagnostic {
        crate::diagnostic::Diagnostic::new(
            crate::diagnostic::ConditionCode::UnchosenSelection,
            vec![self.path.clone()],
            [(
                "identifier".into(),
                crate::json::Value::String(self.identifier.clone()),
            )]
            .into(),
        )
    }

    pub fn check(&self) -> crate::run_report::Check {
        crate::run_report::Check::warning(self.path.clone(), self.diagnostic())
    }
}
