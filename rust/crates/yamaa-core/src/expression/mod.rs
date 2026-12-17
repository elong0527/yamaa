//! The one closed expression language of fields typed `predicate` and
//! `aggregate.expr`, and of text in an expression field.

mod bind;
mod columns;
mod evaluate;
mod syntax;
mod typed;
mod types;

pub use bind::{compile, AggregateResult, CompiledExpression, Reduction, ReductionOperand};
pub use columns::{Column, ColumnResolver, Lent, Stop};
pub use evaluate::{Condition, ErrorKind, EvaluationError, Resolved, Resolver, Step, Truth};
pub use syntax::{
    parse, Comparison, Node, NodeKind, Parsed, SourcePosition, SourceSpan, TemporalKind,
};
pub use types::TypeFinding;

/// The closed function and reducer vocabularies, generated from the
/// grammar's `vocabulary`.
pub use crate::expression_table::{Function, FunctionResult, Reducer, RESERVED};

use crate::temporal::TemporalError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    /// A Boolean root with three-valued logic.
    Predicate,
    /// A numeric root, or a bare reduction, over a relation.
    Aggregate,
    /// Any value as root over the current row (FORMULA-27).
    Derivation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Construct {
    /// A comparison, `IN`, `BETWEEN`, `LIKE` or `IS NULL`.
    Comparison,
    /// `AND`, `OR`, `NOT`, `TRUE` or `FALSE`.
    Boolean,
    String,
    Temporal,
}

impl Construct {
    pub fn name(self) -> &'static str {
        match self {
            Self::Comparison => "comparison",
            Self::Boolean => "boolean",
            Self::String => "string",
            Self::Temporal => "temporal",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Syntax,
    InvalidTemporal {
        kind: TemporalKind,
        error: TemporalError,
    },
    InvalidEscape,
    InvalidRegex {
        byte: usize,
        reason: &'static str,
    },
    /// A `str_contains` pattern that is not a string literal (FORMULA-8).
    PatternNotLiteral,
    IntegerOverflow {
        literal: String,
    },
    ProhibitedConstruct {
        construct: Construct,
    },
    /// A function or reducer the context does not admit, or another arity.
    /// The count is present only for a function the context admits.
    ProhibitedFunction {
        /// The written name, which starts at the finding's position.
        function: String,
        argument_count: Option<usize>,
    },
    NestedReduction {
        outer: Reducer,
        inner: Reducer,
    },
    /// A reducer written with more than its one argument (FORMULA-18).
    ReducerArguments {
        reducer: Reducer,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resource {
    Depth,
    Regex(crate::portable_regex::Resource),
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CompileError {
    #[error("expression invalid: position={position:?}, failure={failure:?}, message={message:?}")]
    Invalid {
        position: SourcePosition,
        failure: Failure,
        /// The production's explanation; hosts add the source location.
        message: String,
    },
    #[error("expression limit: position={position:?}, resource={resource:?}, limit={limit:?}")]
    Limit {
        position: SourcePosition,
        resource: Resource,
        limit: usize,
    },
}
