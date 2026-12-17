//! The executor's scalar verbs (#2844, owner decision 6).
//!
//! A verb's schema module generates its variant of [`ScalarOp`] and how the
//! lowering reads it ([`crate::expression_table`]); a new verb then changes
//! only the executor: this module's arms, its operation type and the
//! operation's evaluation.

mod extremes;
mod imputation;
mod mapping_cut;
mod rounding;
mod str_case;
mod str_decimal;
mod str_extract;
mod str_pad;
mod str_position;
mod str_template;
mod temporal;

pub(crate) use temporal::difference;

use crate::ast::{self, ExprId, ExprKind, ScalarOp, Slot, Spec};
use crate::dataset::{
    Assignment, ContextualMatch, Expression, Imputation, MatchRead, MatchValue, Rounding, Temporal,
};
use crate::diagnostic::Diagnostic;
use crate::mapping_cut::MappingCut;
use crate::result_type::ResultType;
use crate::text_case::StringCase;
use crate::text_decimal::StringDecimal;
use crate::text_extract::StringExtract;
use crate::text_missing::MissingCountedText;
use crate::text_pad::StringPad;
use crate::text_position::{StringLength, StringSubstr};
use crate::text_replace::StringReplace;
use crate::text_template::StringTemplate;
use crate::value::{ColumnType, Value};

impl ScalarOp {
    /// The verb's result type (EXPR-14), fixed by the verb or set by its
    /// written `type`, unit or dictionary.
    pub(crate) fn result_type(&self, operands: &mut dyn Iterator<Item = ResultType>) -> ResultType {
        let temporal = |kind: &ast::TemporalType| match kind {
            ast::TemporalType::Date => ResultType::DATE,
            ast::TemporalType::DateTime => ResultType::DATETIME,
        };
        match self {
            Self::RoundHalfAwayFromZero { .. } | Self::DurationValue { .. } => ResultType::FLOAT,
            Self::Diff {
                kind: ast::TemporalType::DateTime,
                unit,
                ..
            } if *unit != ast::TimeUnit::Second => ResultType::FLOAT,
            Self::Diff { .. }
            | Self::StudyDay
            | Self::ToEpochDay
            | Self::TimeOfDay
            | Self::StrLength => ResultType::INT,
            Self::ToTime => ResultType::TIME,
            Self::Shift { kind, .. } | Self::Impute { kind, .. } => temporal(kind),
            Self::ToDate => ResultType::DATE,
            Self::Dtc { .. }
            | Self::DurationText { .. }
            | Self::CalendarDuration
            | Self::DateText { .. }
            | Self::Precision { .. }
            | Self::ImputationFlag { .. }
            | Self::StrCase { .. }
            | Self::StrPad { .. }
            | Self::StrSubstr { .. }
            | Self::StrDecimal { .. }
            | Self::StrExtract { .. }
            | Self::StrReplace { .. }
            | Self::StrTemplate { .. }
            | Self::Decode { .. }
            | Self::Cut { .. } => ResultType::STR,
            Self::Mapping {
                dict: ast::Dictionary::Inline(entries),
                ..
            } => entries
                .iter()
                .fold(ResultType::MISSING, |kind, (_, value)| {
                    kind.or(value.value.result_type())
                }),
            // A dictionary resource is refused before typing.
            Self::Mapping { .. } => ResultType::UNKNOWN,
            Self::Greatest | Self::Least => operands.fold(ResultType::MISSING, ResultType::or),
        }
    }

    /// Whether the verb reads its operand in `slot` only when its source
    /// needs it: an `impute`'s bounds and fallback.
    pub(crate) fn conditional(&self, slot: Slot) -> bool {
        matches!(self, Self::Impute { .. })
            && matches!(slot, Slot::NotBefore | Slot::NotAfter | Slot::Fallback)
    }

    pub(crate) fn scan(&self) -> OperandScan {
        match self {
            Self::Diff { .. } | Self::StudyDay => OperandScan::Twice,
            Self::StrTemplate { .. } => OperandScan::Placeholders,
            _ => OperandScan::Operands,
        }
    }

    /// Whether a lookup key's match value holding the verb matches on one
    /// read of its source, transformed, rather than as an expression.
    pub(crate) fn key_read(&self) -> bool {
        matches!(self, Self::StrPad { .. })
    }

    pub(crate) fn stays_in_column_phase(&self) -> bool {
        matches!(self, Self::Mapping { .. })
    }

    /// `greatest` and `least` count one more level against the compiler's limit.
    pub(crate) fn operand_depth(&self) -> usize {
        usize::from(matches!(self, Self::Greatest | Self::Least))
    }

    pub(crate) fn preflight(&self) -> Option<Preflight> {
        Some(match self {
            Self::RoundHalfAwayFromZero { .. } => Preflight::Rounding,
            Self::Diff { .. }
            | Self::StudyDay
            | Self::ToEpochDay
            | Self::Shift { .. }
            | Self::DurationValue { .. }
            | Self::DurationText { .. }
            | Self::CalendarDuration
            | Self::Dtc { .. }
            | Self::TimeOfDay
            | Self::ToTime => Preflight::Temporal,
            Self::Impute { .. }
            | Self::Precision { .. }
            | Self::ImputationFlag { .. }
            | Self::ToDate
            | Self::DateText { .. } => Preflight::Imputation,
            Self::StrCase { .. } => Preflight::Case,
            Self::Greatest | Self::Least => Preflight::Extremes,
            Self::StrExtract { .. } | Self::StrReplace { .. } => Preflight::Extraction,
            Self::StrTemplate { .. } => Preflight::Template,
            Self::StrSubstr { .. } | Self::StrLength => Preflight::Position,
            Self::StrDecimal { .. } => Preflight::Decimal,
            Self::StrPad { .. } | Self::Mapping { .. } | Self::Decode { .. } | Self::Cut { .. } => {
                return None
            }
        })
    }

    /// Whether a first row template's SELF read through one of the verb's
    /// operands is reported at that operand, or at the verb (LOOKUP-7).
    pub(crate) fn cites_operands(&self) -> bool {
        matches!(self, Self::Greatest | Self::Least)
    }

    /// The row of SUB-19's table a derivation holding the verb falls in.
    pub(crate) fn recode(&self) -> Recode {
        match self {
            Self::Mapping { .. }
            | Self::Decode { .. }
            | Self::StrCase { .. }
            | Self::StrPad { .. }
            | Self::StrSubstr { .. }
            | Self::StrReplace { .. }
            | Self::StrExtract { .. }
            | Self::ToDate
            | Self::DurationText { .. }
            | Self::DateText { .. } => Recode::Source,
            Self::Dtc { .. } => Recode::Parts,
            Self::StrTemplate { template }
                if StringTemplate::new(template.clone(), "origin".into(), None)
                    .is_ok_and(|parsed| parsed.declaration_diagnostic().is_none()) =>
            {
                Recode::Template
            }
            _ => Recode::Computed,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OperandScan {
    Operands,
    /// `diff` and `study_day` are scanned as operands and again as their two dates.
    Twice,
    Placeholders,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Preflight {
    Rounding,
    Temporal,
    Imputation,
    Case,
    Extremes,
    Extraction,
    Template,
    Position,
    Decimal,
}

impl Preflight {
    /// Every check, in the order preparation reports them.
    pub(crate) const ORDER: [Self; 9] = [
        Self::Rounding,
        Self::Temporal,
        Self::Imputation,
        Self::Case,
        Self::Extremes,
        Self::Extraction,
        Self::Template,
        Self::Position,
        Self::Decimal,
    ];

    pub(crate) fn sites(self) -> Sites {
        match self {
            Self::Rounding | Self::Temporal => Sites::Defaults,
            Self::Imputation | Self::Case | Self::Extremes => Sites::Derivations,
            Self::Extraction | Self::Template | Self::Position | Self::Decimal => Sites::Everywhere,
        }
    }

    /// Whether the check visits a spec with row templates: rounding, which
    /// types only bare names, checks nothing there, since a bare name's
    /// phase is binding's to decide.
    pub(crate) fn with_row_templates(self) -> bool {
        self != Self::Rounding
    }
}

/// The derivations a preflight check visits, each position at and below
/// them where a verb nests (EXPR-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sites {
    Defaults,
    Derivations,
    Everywhere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Recode {
    Computed,
    Source,
    Parts,
    Template,
}

/// `declared` types a name before any schema is captured; with `rows` a bare
/// name's phase is binding's to decide, so a check that types bare names
/// leaves them untyped.
pub(crate) fn preflight(
    spec: &Spec,
    e: ExprId,
    declared: &dyn Fn(&str) -> Option<ColumnType>,
    rows: bool,
) -> Result<Vec<Diagnostic>, Refusal> {
    let ExprKind::Scalar { op, .. } = &spec.expr(e).kind else {
        return Err(Refusal::Internal);
    };
    match op.preflight() {
        Some(Preflight::Rounding) => Ok(rounding::preflight(spec, e)),
        Some(Preflight::Temporal) => temporal::preflight(spec, e, declared, rows),
        Some(Preflight::Imputation) => imputation::preflight(spec, e, declared, rows),
        Some(Preflight::Case) => str_case::preflight(spec, e, declared, rows),
        Some(Preflight::Extremes) => Ok(extremes::preflight(spec, e, declared)),
        Some(Preflight::Extraction) => str_extract::preflight(spec, e, declared, rows),
        Some(Preflight::Template) => str_template::preflight(spec, e, declared, rows),
        Some(Preflight::Position) => str_position::preflight(spec, e, declared, rows),
        Some(Preflight::Decimal) => str_decimal::preflight(spec, e, declared, rows),
        None => Ok(Vec::new()),
    }
}

#[derive(Debug)]
pub(crate) enum Refusal {
    /// Declaration findings, in the order they are written.
    Findings(Vec<Diagnostic>),
    Literal {
        literal: ast::Literal,
        path: String,
    },
    Pattern {
        resource: crate::portable_regex::Resource,
        limit: usize,
        path: String,
    },
    Unsupported {
        operation: &'static str,
        path: String,
    },
    /// A shape the tree's admission refuses before any verb is built.
    Internal,
}

#[derive(Clone, Debug)]
pub(crate) struct Operation {
    kind: Kind,
    operands: Vec<Operand>,
}

#[derive(Clone, Debug)]
enum Kind {
    Round(Rounding),
    Temporal(Temporal),
    Imputation(Imputation),
    StrCase(StringCase),
    StrPad(Result<StringPad, Diagnostic>),
    StrSubstr(Result<StringSubstr, Diagnostic>),
    StrLength(StringLength),
    StrDecimal(StringDecimal),
    StrExtract(StringExtract),
    StrReplace(StringReplace),
    StrTemplate(StringTemplate),
    Extreme {
        largest: bool,
        sources: Vec<String>,
        path: String,
    },
    MappingCut(MappingCut),
}

/// What binding reads, and where binding and `check()` report the read.
#[derive(Clone, Debug)]
pub(crate) struct Operand {
    pub(crate) read: Read,
    pub(crate) path: String,
}

#[derive(Clone, Debug)]
pub(crate) enum Read {
    Name(String),
    Literal(Value),
    Source(ExprId),
}

impl Operand {
    fn name(name: &str, path: String) -> Self {
        Self {
            read: Read::Name(name.into()),
            path,
        }
    }
}

/// Which type authority binding consults for a verb's operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Typing {
    /// None: preflight types them, or the executor does.
    None,
    /// Each operand once it binds, by the reading scope's catalog alone,
    /// which does not type a lookup's field.
    Catalog,
    /// As `Catalog`, but not in a spec without row templates, whose names
    /// preflight typed.
    RowTemplates,
    /// Each operand once it binds, by what it binds to: a lookup's field by
    /// its donor's captured type, anything else by the catalog.
    Bound,
    /// Each operand once it binds, by its captured type: a name a lookup
    /// selects by its donor's, anything else by the catalog.
    Captured,
    /// Every operand by its captured type, bound or not, compared together
    /// once all are read ([`Operation::incomparable`]).
    Together,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Completion {
    /// Every operand bound and accepted.
    Operands,
    /// No finding since binding began.
    Findings,
}

/// A verb's own refusal of an operand whose name is unknown, in place of
/// the reference refusal binding reports.
#[derive(Clone, Debug)]
pub(crate) struct Unknown {
    pub(crate) diagnostic: Diagnostic,
    /// Whether it replaces the refusal of a qualified name too, or only of
    /// a bare one.
    pub(crate) qualified: bool,
}

impl Operation {
    pub(crate) fn from_tree(spec: &Spec, e: ExprId) -> Result<Self, Refusal> {
        let ExprKind::Scalar { op, .. } = &spec.expr(e).kind else {
            return Err(Refusal::Internal);
        };
        match op {
            ScalarOp::RoundHalfAwayFromZero { .. } => rounding::from_tree(spec, e),
            ScalarOp::Diff { .. }
            | ScalarOp::StudyDay
            | ScalarOp::ToEpochDay
            | ScalarOp::Shift { .. }
            | ScalarOp::DurationValue { .. }
            | ScalarOp::DurationText { .. }
            | ScalarOp::CalendarDuration
            | ScalarOp::Dtc { .. }
            | ScalarOp::TimeOfDay
            | ScalarOp::ToTime => temporal::from_tree(spec, e),
            ScalarOp::Impute { .. }
            | ScalarOp::Precision { .. }
            | ScalarOp::ImputationFlag { .. }
            | ScalarOp::ToDate
            | ScalarOp::DateText { .. } => imputation::from_tree(spec, e),
            ScalarOp::StrCase { .. } => str_case::from_tree(spec, e),
            ScalarOp::StrPad { .. } => str_pad::from_tree(spec, e),
            ScalarOp::StrSubstr { .. } | ScalarOp::StrLength => str_position::from_tree(spec, e),
            ScalarOp::StrDecimal { .. } => str_decimal::from_tree(spec, e),
            ScalarOp::StrExtract { .. } | ScalarOp::StrReplace { .. } => {
                str_extract::from_tree(spec, e)
            }
            ScalarOp::StrTemplate { .. } => str_template::from_tree(spec, e),
            ScalarOp::Greatest | ScalarOp::Least => extremes::from_tree(spec, e),
            ScalarOp::Mapping { .. } | ScalarOp::Cut { .. } | ScalarOp::Decode { .. } => {
                mapping_cut::from_tree(spec, e)
            }
        }
    }

    pub(crate) fn operands(&self) -> &[Operand] {
        &self.operands
    }

    /// The refusal of a value of `kind` at the operand `index`, when the verb
    /// does not accept it.
    pub(crate) fn check(&self, index: usize, kind: ColumnType) -> Option<Diagnostic> {
        let actual = kind.name();
        let text = kind == ColumnType::Str;
        match &self.kind {
            Kind::Round(rounding) => (!matches!(kind, ColumnType::Int | ColumnType::Float))
                .then(|| Rounding::input_diagnostic(rounding.source(), rounding.path(), actual)),
            Kind::Temporal(operation) => (!operation.accepts(index, kind))
                .then(|| operation.operand_diagnostic(index, actual)),
            Kind::Imputation(operation) if index == 0 => {
                (!operation.accepts(kind)).then(|| operation.input_diagnostic(actual))
            }
            Kind::Imputation(operation) => {
                let (field, name) = operation.operands().nth(index)?;
                (!operation.accepts_operand(kind))
                    .then(|| operation.operand_input_diagnostic(field, name, actual))
            }
            Kind::StrCase(operation) => (!text).then(|| operation.input_diagnostic(actual)),
            Kind::StrSubstr(Ok(operation)) => (!text).then(|| operation.input_diagnostic(actual)),
            Kind::StrLength(operation) => (!text).then(|| operation.input_diagnostic(actual)),
            Kind::StrDecimal(operation) => (!matches!(kind, ColumnType::Int | ColumnType::Float))
                .then(|| {
                    StringDecimal::input_diagnostic(operation.source(), operation.path(), actual)
                }),
            Kind::StrExtract(operation) => (!text).then(|| operation.input_diagnostic(actual)),
            Kind::StrReplace(operation) => {
                (!text).then(|| operation.search().input_diagnostic(actual))
            }
            Kind::StrTemplate(operation) => (!text)
                .then(|| operation.input_diagnostic(index, actual))
                .flatten(),
            Kind::MappingCut(operation) => {
                (!operation.accepts(kind)).then(|| operation.input_diagnostic(actual))
            }
            // A defective `str_substr` is refused at its declaration, before
            // binding reads its source.
            Kind::StrPad(_) | Kind::StrSubstr(Err(_)) | Kind::Extreme { .. } => None,
        }
    }

    pub(crate) fn typing(&self) -> Typing {
        match &self.kind {
            Kind::Round(_) | Kind::Imputation(_) | Kind::StrPad(_) => Typing::None,
            Kind::StrExtract(_)
            | Kind::StrReplace(_)
            | Kind::StrTemplate(_)
            | Kind::StrSubstr(_)
            | Kind::StrLength(_) => Typing::Catalog,
            Kind::StrCase(_) => Typing::RowTemplates,
            Kind::Temporal(_) | Kind::StrDecimal(_) => Typing::Bound,
            Kind::MappingCut(_) => Typing::Captured,
            Kind::Extreme { .. } => Typing::Together,
        }
    }

    /// VALUE-19: operands of the captured types `types`, every one known,
    /// that do not all compare with the first.
    pub(crate) fn incomparable(&self, types: &[Option<ColumnType>]) -> Option<Diagnostic> {
        let Kind::Extreme { sources, path, .. } = &self.kind else {
            return None;
        };
        let types = types.iter().copied().collect::<Option<Vec<_>>>()?;
        extremes::incomparable(sources, &types, path)
    }

    pub(crate) fn unknown(&self, index: usize) -> Option<Unknown> {
        match &self.kind {
            Kind::StrExtract(operation) => Some(Unknown {
                diagnostic: operation.unknown_diagnostic(),
                qualified: true,
            }),
            Kind::StrReplace(operation) => Some(Unknown {
                diagnostic: operation.search().unknown_diagnostic(),
                qualified: true,
            }),
            Kind::StrTemplate(operation) => {
                operation
                    .unknown_diagnostic(index)
                    .map(|diagnostic| Unknown {
                        diagnostic,
                        qualified: false,
                    })
            }
            _ => None,
        }
    }

    pub(crate) fn completion(&self) -> Completion {
        match &self.kind {
            Kind::StrTemplate(_) | Kind::Extreme { .. } => Completion::Findings,
            _ => Completion::Operands,
        }
    }

    /// A declaration finding binding reports in place of every operand: a
    /// template's syntax (TEXT-3).
    pub(crate) fn refusal(&self) -> Option<&Diagnostic> {
        match &self.kind {
            Kind::StrTemplate(operation) => operation.declaration_diagnostic(),
            _ => None,
        }
    }

    /// A declaration finding binding reports once every operand is bound and
    /// accepted: an extraction's pattern or group.
    pub(crate) fn late_refusal(&self) -> Option<&Diagnostic> {
        match &self.kind {
            Kind::StrExtract(operation) => operation.declaration_diagnostic(),
            Kind::StrReplace(operation) => operation.search().declaration_diagnostic(),
            _ => None,
        }
    }

    /// The declaration defect that leaves the verb without an operation,
    /// which binding reports at its derivation's checkpoint, before any
    /// reference binds: a `str_pad` width (TEXT-2), a `str_substr`'s fields
    /// (TEXT-13, TEXT-16).
    pub(crate) fn defect(&self) -> Option<&Diagnostic> {
        match &self.kind {
            Kind::StrPad(Err(defect)) | Kind::StrSubstr(Err(defect)) => Some(defect),
            _ => None,
        }
    }

    pub(crate) fn literal_findings(&self) -> Vec<Diagnostic> {
        match &self.kind {
            Kind::Temporal(operation) => temporal::literal_findings(operation),
            _ => Vec::new(),
        }
    }

    pub(crate) fn plan(&self, mut operands: Vec<Assignment>) -> Option<Expression> {
        let mut source = || {
            (operands.len() == 1)
                .then(|| operands.pop())
                .flatten()
                .map(std::boxed::Box::new)
        };
        Some(match &self.kind {
            Kind::Round(rounding) => Expression::Round {
                source: source()?,
                rounding: rounding.clone(),
            },
            Kind::StrCase(operation) => Expression::StrCase {
                source: source()?,
                operation: operation.clone(),
            },
            Kind::StrPad(Ok(operation)) => Expression::StrPad {
                source: source()?,
                operation: operation.clone(),
            },
            Kind::StrPad(Err(_)) | Kind::StrSubstr(Err(_)) => return None,
            Kind::StrSubstr(Ok(operation)) => Expression::StrSubstr {
                source: source()?,
                operation: operation.clone(),
            },
            Kind::StrLength(operation) => Expression::StrLength {
                source: source()?,
                operation: operation.clone(),
            },
            Kind::StrDecimal(operation) => Expression::StrDecimal {
                source: source()?,
                operation: operation.clone(),
            },
            Kind::StrExtract(operation) => Expression::StrExtract {
                source: source()?,
                operation: operation.clone(),
            },
            Kind::StrReplace(operation) => Expression::StrReplace {
                source: source()?,
                operation: operation.clone(),
            },
            // Collection multiplicity belongs to the mapping or cut; its
            // source's own reads keep the authored `.source` leaf.
            Kind::MappingCut(operation) => Expression::MappingCut {
                source: source().map(|source| {
                    std::boxed::Box::new(Assignment {
                        path: operation.path().into(),
                        ..*source
                    })
                })?,
                operation: operation.clone(),
            },
            Kind::Temporal(operation) => Expression::Temporal {
                operands,
                operation: operation.clone(),
            },
            Kind::Imputation(operation) => Expression::Imputation {
                operands,
                operation: operation.clone(),
            },
            Kind::StrTemplate(operation) => Expression::StrTemplate {
                operands,
                operation: operation.clone(),
            },
            Kind::Extreme { largest, .. } => Expression::Extreme {
                operands,
                largest: *largest,
            },
        })
    }

    pub(crate) fn match_value(&self, read: MatchRead) -> Option<MatchValue> {
        match &self.kind {
            Kind::StrPad(operation) => Some(MatchValue::StrPad {
                read,
                operation: operation.as_ref().ok().cloned(),
            }),
            _ => None,
        }
    }

    pub(crate) fn contextual_match(&self, identifier: String) -> Option<ContextualMatch> {
        match &self.kind {
            Kind::StrPad(operation) => Some(ContextualMatch::StrPad {
                identifier,
                operation: operation.as_ref().ok().cloned(),
            }),
            _ => None,
        }
    }
}

fn path(spec: &Spec, e: ExprId) -> String {
    spec.cite(spec.expr(e).meta)
}

fn operand(operands: &[ast::Operand], slot: Slot) -> Option<ExprId> {
    operands
        .iter()
        .find(|operand| operand.slot == slot)
        .map(|operand| operand.expr)
}

fn name(spec: &Spec, e: ExprId) -> Option<&str> {
    match &spec.expr(e).kind {
        ExprKind::Ref(name) => Some(name.as_str()),
        _ => None,
    }
}

fn operand_name<'s>(spec: &'s Spec, operands: &[ast::Operand], slot: Slot) -> Option<&'s str> {
    operand(operands, slot).and_then(|e| name(spec, e))
}

fn literal(literal: &ast::Literal, path: String) -> Result<Value, Refusal> {
    literal.value().ok_or_else(|| Refusal::Literal {
        literal: literal.clone(),
        path,
    })
}

fn handler(spec: &Spec, handler: Option<&ast::Constant>) -> Result<Option<Value>, Refusal> {
    handler
        .map(|handler| literal(&handler.value, spec.cite(handler.meta)))
        .transpose()
}
