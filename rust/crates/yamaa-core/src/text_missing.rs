//! The text operations of one source that recover a missing source. The run
//! counts the recovery under `missing`.
use crate::{diagnostic::Diagnostic, limits::LimitExceeded, table::ValueRef, value::Value};

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Value(Value),
    Recovered,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("text operation diagnostic: {0:?}")]
    Diagnostic(Diagnostic),
    #[error("text operation: {0}")]
    Limit(LimitExceeded),
}

pub trait MissingCountedText {
    fn path(&self) -> &str;
    fn missing(&self) -> Option<&Value>;
    /// Missing precedes the source's type: a missing source is `Recovered`.
    fn apply(&self, value: ValueRef<'_>) -> Result<Step, Error>;
    fn missing_substitute(&self) -> Value {
        self.missing().cloned().unwrap_or(Value::Missing)
    }
}
