pub use crate::bound_expression::BoundNumeric;
use crate::bound_expression::Read;
use crate::{
    bound_expression::{BindingError, BoundPredicate},
    table::{TableSchema, ValueRef},
    value::Value,
};
use std::{collections::BTreeMap, vec};
mod conversion;
pub use conversion::ConversionHandler;
mod count;
pub use count::{share, CountBoundError, RowCount, RowCountBound};
mod flags;
pub use flags::{flag_condition_diagnostic, Flag, FlagBinding, FlagError, FlagRead};
mod functions;
pub use functions::{BoundProjectFunction, FunctionArgument, FunctionInput};
mod aggregate;
pub use aggregate::{
    AggregateBinding, AggregateBindingError, AggregateDerivation, AggregatePhase,
    AggregateRelation, AggregateRowContext, AggregateSource, BoundAggregate,
};
pub(crate) mod odm;
pub use odm::{BoundOdm, OdmRead, OdmScope, OdmTemplateScope};
mod intermediates;
pub(crate) use intermediates::{read_handlers, ReadHandlers};
pub use intermediates::{
    visit_output_dependencies, Intermediate, IntermediateDerivations, IntermediateUnique, Nearest,
    Pivot, RecordMatchKey, SourceSchemas,
};
pub(crate) mod relation_predicates;
pub use relation_predicates::{CurrentField, CurrentRead, RelationPredicate};
mod relation_range;
pub use relation_range::{
    RelationRange, RelationRangeBound, RelationRangeError, RelationRangeFailure, RelationRangeTypes,
};
mod self_relations;
pub use self_relations::IntermediateSource;
mod pairs;
pub use pairs::{PairCount, PairJoin, PairKey, PairRecords, PairSide, PairValue, RecordPort};
mod match_expression;
mod match_values;
pub use match_expression::MatchExpression;
pub use match_values::{ContextualMatch, IntermediateKey, MatchRead, MatchValue};
mod joined;
pub use joined::JoinedRead;
mod rounding;
pub use rounding::{InvalidDigits, Rounding};
mod imputation;
pub(crate) use imputation::completion_policy_findings;
pub use imputation::{
    completion_policy, Completion, DatePolicyError, DayDeclaration, DayRule, FlagPart, Imputation,
    ImputationKind, ImputationStep, Pending, TemporalType, TimeRule,
};
mod duration;
mod temporal;
mod temporal_arithmetic;
pub use crate::text_case::StringCase;
pub use crate::text_decimal::StringDecimal;
pub use crate::text_extract::StringExtract;
pub use crate::text_pad::StringPad;
pub use crate::text_position::{StringLength, StringSubstr};
pub use crate::text_replace::StringReplace;
pub use crate::text_template::StringTemplate;
pub use temporal::{
    CalendarUnit, DateBounds, ElapsedUnit, InvalidTemporal, Temporal, TemporalKind, DATE_PARTS,
};
pub use temporal_arithmetic::TemporalStep;
mod selection;
pub use selection::{FirstAvailable, SelectionRead, SelectionSource};
mod row_stages;
pub use row_stages::{read_requires_window, window_stages};
mod row_drivers;
mod windows;
pub use windows::{ContextWindow, OrderTerm, Window, WindowKind};
mod cut;
pub(crate) mod recurrence;
pub use cut::PartitionCut;
pub mod resolved;
pub use resolved::{ResolutionError, ResolvedPlan};
mod columnar;
pub use columnar::{PartitionSource, SharedDecode};

#[derive(Clone, Debug, PartialEq)]
pub enum Expression {
    Joined(std::boxed::Box<JoinedRead>),
    Odm(std::boxed::Box<BoundOdm>),
    Aggregate(std::boxed::Box<BoundAggregate>),
    MappingCut {
        source: std::boxed::Box<Assignment>,
        operation: crate::mapping_cut::MappingCut,
    },
    Extreme {
        operands: Vec<Assignment>,
        largest: bool,
    },
    StrTemplate {
        operands: Vec<Assignment>,
        operation: StringTemplate,
    },
    StrExtract {
        source: std::boxed::Box<Assignment>,
        operation: StringExtract,
    },
    StrReplace {
        source: std::boxed::Box<Assignment>,
        operation: StringReplace,
    },
    StrCase {
        source: std::boxed::Box<Assignment>,
        operation: StringCase,
    },
    StrPad {
        source: std::boxed::Box<Assignment>,
        operation: StringPad,
    },
    StrSubstr {
        source: std::boxed::Box<Assignment>,
        operation: StringSubstr,
    },
    StrLength {
        source: std::boxed::Box<Assignment>,
        operation: StringLength,
    },
    StrDecimal {
        source: std::boxed::Box<Assignment>,
        operation: StringDecimal,
    },
    /// Only the first TRUE branch is evaluated; FALSE and UNKNOWN continue.
    Case(Vec<CaseBranch>),
    Literal(Value),
    SourceBinding {
        source: std::boxed::Box<Assignment>,
        absent: Option<Value>,
        /// Whether the binding declares `keep`, whose choices among several
        /// records count at the read's `multiple_matches` site.
        selection_declared: bool,
        variable: String,
        path: String,
    },
    /// An implicit join on completed output keys (LOOKUP-1).
    SourceLookup {
        lookup: Lookup,
        range: Option<RelationRange>,
        filter: Option<BoundPredicate>,
        selection: Option<SourceSelection>,
        absence: Option<JoinAbsence>,
    },
    /// A source binding's implicit join on its declared port.
    JoinedSource {
        read: std::boxed::Box<JoinedRead>,
        range: Option<RelationRange>,
        filter: Option<BoundPredicate>,
        selection: Option<SourceSelection>,
        absence: Option<JoinAbsence>,
    },
    Flag(Flag),
    Compute(BoundNumeric),
    Round {
        source: std::boxed::Box<Assignment>,
        rounding: Rounding,
    },
    Imputation {
        operands: Vec<Assignment>,
        operation: Imputation,
    },
    Temporal {
        operands: Vec<Assignment>,
        operation: Temporal,
    },
    ProjectFunction(BoundProjectFunction),
    Window(Window),
    ContextWindow(ContextWindow),
    FirstAvailable(std::boxed::Box<FirstAvailable>),
    Source(usize),
    Intermediate {
        index: usize,
        column: usize,
    },
    Collect {
        column: usize,
        identifier: String,
        filter: Option<BoundPredicate>,
        selection: Option<SourceSelection>,
    },
    Column(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CaseBranch {
    pub when: Option<BoundPredicate>,
    pub assignment: std::boxed::Box<Assignment>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    First,
    Last,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceSelection {
    pub order_by: Vec<OrderTerm>,
    pub keep: Keep,
}

/// How a read through an implicit join answers a row whose match finds no
/// record, or whose match value is missing (LOOKUP-24).
#[derive(Clone, Debug, PartialEq)]
pub struct JoinAbsence {
    pub path: String,
    /// The declared `absent` literal; `None` gives missing by default.
    pub absent: Option<Value>,
    pub require_match: bool,
}
impl JoinAbsence {
    pub fn operand(path: &str) -> Self {
        Self {
            path: path.into(),
            absent: None,
            require_match: false,
        }
    }
    pub fn requires_match(&self, input_requires_match: bool) -> bool {
        self.absent.is_none() && (self.require_match || input_requires_match)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecondarySource {
    pub name: String,
    pub schema: TableSchema,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchKey {
    pub source_column: usize,
    pub output_column: usize,
}

/// A many-to-one read; absence is missing and duplicate records remain an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lookup {
    pub source: usize,
    pub column: usize,
    pub keys: Vec<MatchKey>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Assignment {
    pub column: usize,
    pub expression: Expression,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowMode {
    Records,
    Groups(Vec<usize>),
    Keys,
    IntermediateDriver {
        index: usize,
        source: usize,
        mode: std::boxed::Box<RowMode>,
    },
    Driver {
        source: usize,
        mode: std::boxed::Box<RowMode>,
    },
}

/// Assignments are supplied in resolved dependency order, not map iteration order.
#[derive(Clone, Debug, PartialEq)]
pub struct RowTemplate {
    pub mode: RowMode,
    pub assignments: Vec<Assignment>,
    pub filter: Option<BoundPredicate>,
}

/// A column whose templates read different drivers has one binding per driver (#2829).
/// A column's bindings are adjacent in [`DatasetPlan::column_bindings`], in the order of
/// the first template each serves, and its step runs them in that order.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnBinding {
    pub assignment: Assignment,
    /// The row templates whose rows this binding completes, ascending. A
    /// template that derives the column itself is never listed.
    pub templates: Vec<usize>,
    pub scope: ColumnScope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnScope {
    /// Each row's own driver, through the port of the row's template (LOOKUP-1).
    Template,
    /// The whole dataset, through the primary port (LOOKUP-18).
    Dataset,
}

impl ColumnBinding {
    pub fn every_template(assignment: Assignment, templates: &[RowTemplate]) -> Self {
        let templates = templates
            .iter()
            .enumerate()
            .filter(|(_, template)| {
                !template
                    .assignments
                    .iter()
                    .any(|row| row.column == assignment.column)
            })
            .map(|(index, _)| index)
            .collect();
        Self {
            assignment,
            templates,
            scope: ColumnScope::Template,
        }
    }
    /// A key-grain candidate belongs to the sole key template.
    pub fn serves(&self, template: Option<usize>) -> bool {
        self.templates.contains(&template.unwrap_or(0))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Check {
    /// Presence of the owning completed column, before later derivations, on
    /// the rows `when` selects, every row without it; with `max_fraction`, at
    /// most that share of those rows may be missing (CHECK-5).
    NotMissing {
        when: Option<BoundPredicate>,
        max_fraction: Option<f64>,
    },
    Mandatory(Option<RowScope>),
    /// The ISO 8601 form a `str` column's submission data type names (SUB-26).
    DataType {
        form: crate::iso8601::Form,
        scope: Option<RowScope>,
    },
    /// The width a number's submission metadata declares (SUB-29).
    NumericWidth {
        bound: NumericWidth,
        scope: Option<RowScope>,
    },
    AllowedValues(Vec<Value>),
    /// Numeric codes retain their original integer/binary64 representation.
    Codelist {
        id: String,
        values: Vec<Value>,
    },
    /// Selection reads completed where columns, never a donor row or template: each
    /// binding checks the rows its clauses select, and the column's binding every row
    /// no `overrides` clause selects.
    ValueCodelists {
        overrides: Vec<WhereClause>,
        bindings: Vec<ValueCodelist>,
    },
    Inventory {
        values: Vec<Value>,
        scope: Option<InventoryScope>,
    },
    ValueMaxLength {
        max: RowCountBound,
        scope: RowScope,
    },
    /// Each row matches at most one of a column's value-level entries, named
    /// by their identifiers.
    ValueEntries(Vec<(String, WhereClause)>),
    /// A value-level entry, named by its identifier, matches at least one
    /// row; checked at `warning`.
    ValueEntryMatch {
        id: String,
        clause: WhereClause,
    },
    Range {
        min: Option<Value>,
        max: Option<Value>,
    },
    /// Unicode scalar count, rather than encoded bytes or grapheme clusters.
    MaxLength(usize),
    WideMaxLength(RowCountBound),
    /// Search the portable pattern as written over each present string.
    Matches(crate::portable_regex::Pattern),
    /// A core-owned declaration finding deferred until dataset verification.
    InvalidDiagnostic(crate::diagnostic::Diagnostic),
    /// A compiler finding evaluated in declaration order after output keys.
    InvalidDeclaration {
        code: crate::diagnostic::ConditionCode,
        reason: String,
    },
    /// `require` must hold on every row that `when`, if present, binds (CHECK-12).
    Assert {
        when: Option<BoundPredicate>,
        require: BoundPredicate,
    },
    /// Compiler checkpoint before a later deferred declaration error; emits no record.
    PredicateDeclaration(BoundPredicate),
    Unique(Vec<usize>),
    AllOrNone(Vec<usize>),
    RowCount {
        min: Option<i64>,
        max: Option<i64>,
    },
    WideRowCount {
        min: Option<RowCountBound>,
        max: Option<RowCountBound>,
    },
    ScopedRowCount(RowCount),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NumericWidth {
    /// `length`: the characters of the canonical text (VALUE-8) other than a
    /// decimal point, a minus sign included.
    Length(usize),
    /// `significant_digits`: the digits after the canonical text's point.
    SignificantDigits(usize),
    /// A `w.d` `display_format` (XPT-9) with an empty name: the value at `d`
    /// places, as FORMULA-16 rounds it, written in at most `w` characters.
    DisplayFormat {
        text: String,
        width: u16,
        decimals: u16,
    },
}
impl NumericWidth {
    pub fn field(&self) -> &'static str {
        match self {
            Self::Length(_) => "length",
            Self::SignificantDigits(_) => "significant_digits",
            Self::DisplayFormat { .. } => "display_format",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WhereClause {
    pub terms: Vec<WhereTerm>,
}
impl WhereClause {
    pub fn selects(&self, row: &[Value]) -> bool {
        self.terms
            .iter()
            .all(|term| term.selects((&row[term.column]).into()))
    }
    pub fn columns(&self) -> impl Iterator<Item = usize> + '_ {
        self.terms.iter().map(|term| term.column)
    }
}

/// One where column of a clause and the values it lists (SUB-12). An ordered
/// comparator's `bound` is the one value converted to the column's type (D314);
/// `values` then holds the one value as written.
#[derive(Clone, Debug, PartialEq)]
pub struct WhereTerm {
    pub column: usize,
    pub values: Vec<String>,
    pub comparator: crate::ast::Comparator,
    pub bound: Option<Value>,
}
impl WhereTerm {
    pub fn listed(column: usize, values: Vec<String>) -> Self {
        Self {
            column,
            values,
            comparator: crate::ast::Comparator::Listed,
            bound: None,
        }
    }
    /// A missing value is selected only by an exclusion, and a value whose type
    /// cannot compare with an ordered term's bound is not selected.
    pub fn selects(&self, value: ValueRef<'_>) -> bool {
        match (self.comparator.order(), &self.bound) {
            (Some(order), Some(bound)) => crate::value::compare_present_refs(value, bound.into())
                .is_ok_and(|ordering| order.holds(ordering)),
            (Some(_), None) => false,
            (None, _) => {
                let held = match value {
                    ValueRef::Str(value) => self.values.iter().any(|listed| listed == value),
                    _ => false,
                };
                held != self.comparator.excludes()
            }
        }
    }
    /// The comparator Define-XML writes for the term (DEFINE-27).
    pub fn comparator(&self) -> &'static str {
        self.comparator.define_name(self.values.len())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RowScope {
    pub clauses: Vec<WhereClause>,
    pub include: bool,
}
impl RowScope {
    pub fn selects(&self, row: &[Value]) -> bool {
        self.clauses.iter().any(|clause| clause.selects(row)) == self.include
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InventoryScope {
    pub default: bool,
    pub overrides: Vec<(WhereClause, bool)>,
}
impl InventoryScope {
    pub fn selects(&self, row: &[Value]) -> bool {
        self.overrides
            .iter()
            .find(|(clause, _)| clause.selects(row))
            .map_or(self.default, |(_, enabled)| *enabled)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct ValueCodelist {
    pub id: String,
    pub values: Vec<Value>,
    pub clauses: Vec<WhereClause>,
    /// Whether the column itself binds this codelist.
    pub default: bool,
    /// The authored path of the first declaration binding this codelist.
    pub path: String,
}

impl Check {
    pub const NOT_MISSING: Self = Self::NotMissing {
        when: None,
        max_fraction: None,
    };
    /// The completed columns a column check's `when` reads, each once, in
    /// first-read order (CHECK-5).
    pub fn when_columns(&self) -> Vec<usize> {
        let mut columns = Vec::new();
        if let Self::NotMissing {
            when: Some(when), ..
        } = self
        {
            for binding in when.bindings() {
                if let Read::Column(column) = binding.read {
                    if !columns.contains(&column) {
                        columns.push(column);
                    }
                }
            }
        }
        columns
    }
    pub fn clauses(&self) -> Vec<&WhereClause> {
        match self {
            Self::Mandatory(Some(scope))
            | Self::DataType {
                scope: Some(scope), ..
            }
            | Self::NumericWidth {
                scope: Some(scope), ..
            }
            | Self::ValueMaxLength { scope, .. } => scope.clauses.iter().collect(),
            Self::ValueCodelists {
                overrides,
                bindings,
            } => overrides
                .iter()
                .chain(bindings.iter().flat_map(|binding| &binding.clauses))
                .collect(),
            Self::Inventory {
                scope: Some(scope), ..
            } => scope.overrides.iter().map(|(clause, _)| clause).collect(),
            Self::ValueEntries(entries) => entries.iter().map(|(_, clause)| clause).collect(),
            Self::ValueEntryMatch { clause, .. } => vec![clause],
            _ => Vec::new(),
        }
    }
    pub fn codelist(&self, identifier: &str) -> Option<(&str, &[Value])> {
        match self {
            Self::Codelist { id, values } if id == identifier => Some((id, values)),
            Self::ValueCodelists { bindings, .. } => bindings
                .iter()
                .find(|binding| binding.id == identifier)
                .map(|binding| (binding.id.as_str(), binding.values.as_slice())),
            _ => None,
        }
    }
    pub fn row_count_accepts(&self, count: usize) -> Option<bool> {
        use std::cmp::Ordering;
        Some(match self {
            Self::RowCount { min, max } => {
                let count = count as i128;
                !min.is_some_and(|min| count < i128::from(min))
                    && !max.is_some_and(|max| count > i128::from(max))
            }
            Self::WideRowCount { min, max } => {
                min.as_ref()
                    .is_none_or(|min| min.compare_count(count) != Ordering::Greater)
                    && max
                        .as_ref()
                        .is_none_or(|max| max.compare_count(count) != Ordering::Less)
            }
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verification {
    pub path: String,
    pub check: Check,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VerificationSeverity {
    #[default]
    Error,
    Warning,
}
pub const SEVERITIES: [&str; 2] = ["error", "warning"];
impl VerificationSeverity {
    pub fn name(self) -> &'static str {
        match self {
            Self::Error => SEVERITIES[0],
            Self::Warning => SEVERITIES[1],
        }
    }
}

/// Checks for one declared column, in authored order and its own ID namespace.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnVerifications {
    pub column: usize,
    pub checks: Vec<Verification>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    #[error("dataset invalid columns")]
    InvalidColumns,
    #[error("dataset invalid source")]
    InvalidSource,
    #[error("dataset invalid window")]
    InvalidWindow,
    #[error("dataset invalid intermediate")]
    InvalidIntermediate,
    #[error("dataset invalid function")]
    InvalidFunction,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DatasetPlan {
    source: TableSchema,
    secondary: Vec<SecondarySource>,
    intermediates: Vec<Intermediate>,
    output: TableSchema,
    output_types: Vec<crate::result_type::ResultType>,
    templates: Vec<RowTemplate>,
    row_contexts: Vec<Option<AggregateRowContext>>,
    columns: Vec<ColumnBinding>,
    keys: Vec<usize>,
    verifications: Vec<Verification>,
    column_verifications: Vec<ColumnVerifications>,
    warning_verifications: std::collections::BTreeSet<String>,
    conversion_handlers: Vec<ConversionHandler>,
    conversion_sites: BTreeMap<String, usize>,
    output_order: Vec<OrderTerm>,
    output_filter: Option<BoundPredicate>,
    required_matches: std::collections::BTreeSet<String>,
    pub(crate) recurrences: Vec<recurrence::Recurrence>,
}
impl DatasetPlan {
    #[cfg(test)]
    pub(crate) fn new(
        source: TableSchema,
        output: TableSchema,
        templates: Vec<RowTemplate>,
        columns: Vec<Assignment>,
        keys: Vec<usize>,
        verifications: Vec<Verification>,
    ) -> Self {
        Self::new_with_intermediates(
            SourceSchemas {
                primary: source,
                secondary: Vec::new(),
            },
            Vec::new(),
            output,
            templates,
            columns,
            keys,
            verifications,
        )
    }

    pub(crate) fn new_with_intermediates(
        sources: SourceSchemas,
        intermediates: Vec<Intermediate>,
        output: TableSchema,
        templates: Vec<RowTemplate>,
        columns: Vec<Assignment>,
        keys: Vec<usize>,
        verifications: Vec<Verification>,
    ) -> Self {
        let columns = columns
            .into_iter()
            .map(|assignment| ColumnBinding::every_template(assignment, &templates))
            .collect();
        Self::new_with_bindings(
            sources,
            intermediates,
            output,
            templates,
            columns,
            keys,
            verifications,
        )
    }

    /// Only the specification compiler builds a plan, after it found nothing, so
    /// construction checks nothing: the compiler's findings are the only validation (#2843).
    pub(crate) fn new_with_bindings(
        sources: SourceSchemas,
        intermediates: Vec<Intermediate>,
        output: TableSchema,
        templates: Vec<RowTemplate>,
        columns: Vec<ColumnBinding>,
        keys: Vec<usize>,
        verifications: Vec<Verification>,
    ) -> Self {
        Self::assemble(
            sources,
            intermediates,
            output,
            templates,
            columns,
            keys,
            verifications,
        )
    }

    /// A donor plan has no publication key gate, and a derived column of its
    /// output may have a type decided per value (`output_types`, EXPR-14).
    pub(crate) fn new_donor(
        sources: SourceSchemas,
        intermediates: Vec<Intermediate>,
        output: TableSchema,
        templates: Vec<RowTemplate>,
        columns: Vec<Assignment>,
        output_types: Vec<crate::result_type::ResultType>,
    ) -> Self {
        let columns = columns
            .into_iter()
            .map(|assignment| ColumnBinding::every_template(assignment, &templates))
            .collect();
        Self {
            output_types,
            ..Self::assemble(
                sources,
                intermediates,
                output,
                templates,
                columns,
                Vec::new(),
                Vec::new(),
            )
        }
    }

    fn assemble(
        sources: SourceSchemas,
        intermediates: Vec<Intermediate>,
        output: TableSchema,
        templates: Vec<RowTemplate>,
        columns: Vec<ColumnBinding>,
        keys: Vec<usize>,
        verifications: Vec<Verification>,
    ) -> Self {
        let output_types = output
            .columns()
            .iter()
            .map(|column| crate::result_type::ResultType::column(column.kind))
            .collect();
        Self {
            source: sources.primary,
            secondary: sources.secondary,
            intermediates,
            output,
            output_types,
            templates,
            columns,
            keys,
            verifications,
            row_contexts: Vec::new(),
            column_verifications: Vec::new(),
            warning_verifications: Default::default(),
            conversion_handlers: Vec::new(),
            conversion_sites: BTreeMap::new(),
            output_order: Vec::new(),
            output_filter: None,
            required_matches: Default::default(),
            recurrences: Vec::new(),
        }
    }
}

impl DatasetPlan {
    pub(crate) fn with_recurrences(mut self, recurrences: Vec<recurrence::Recurrence>) -> Self {
        self.recurrences = recurrences;
        self
    }
    pub(crate) fn with_output_order(mut self, terms: Vec<OrderTerm>) -> Self {
        self.output_order = terms;
        self
    }
    /// Presentation occurs only after all keys and verifications succeed.
    pub fn output_order(&self) -> &[OrderTerm] {
        &self.output_order
    }
    /// The predicate keeping completed rows, over the declared columns
    /// alone, before keys and verifications (OUTPUT-13).
    pub(crate) fn with_output_filter(mut self, filter: Option<BoundPredicate>) -> Self {
        self.output_filter = filter;
        self
    }
    pub fn output_filter(&self) -> Option<&BoundPredicate> {
        self.output_filter.as_ref()
    }
    /// Name the inputs declaring `require_match: true`: a read through an implicit join
    /// to one of them that finds no record fails, unless the read declares its own
    /// `absent` answer (LOOKUP-24).
    pub(crate) fn with_required_matches(
        mut self,
        inputs: impl IntoIterator<Item = String>,
    ) -> Self {
        self.required_matches = inputs.into_iter().collect();
        self
    }
    pub fn requires_match(&self, input: &str) -> bool {
        self.required_matches.contains(input)
    }
    pub(crate) fn required_matches(&self) -> &std::collections::BTreeSet<String> {
        &self.required_matches
    }
    pub(crate) fn with_warning_verifications(mut self, paths: Vec<String>) -> Self {
        self.warning_verifications = paths.into_iter().collect();
        self
    }
    pub fn verification_severity(&self, path: &str) -> VerificationSeverity {
        if self.warning_verifications.contains(path) {
            VerificationSeverity::Warning
        } else {
            VerificationSeverity::Error
        }
    }
    pub(crate) fn with_column_verifications(mut self, groups: Vec<ColumnVerifications>) -> Self {
        self.column_verifications = groups;
        self
    }

    /// Checks in declared column order, independently of dependency order.
    pub fn column_verifications(&self) -> &[ColumnVerifications] {
        &self.column_verifications
    }
    pub fn source(&self) -> &TableSchema {
        &self.source
    }
    pub fn secondary(&self) -> &[SecondarySource] {
        &self.secondary
    }
    pub fn intermediates(&self) -> &[Intermediate] {
        &self.intermediates
    }
    pub fn output(&self) -> &TableSchema {
        &self.output
    }
    /// Physical layout slots do not promise a type for untyped donor results.
    pub(crate) fn output_kind(&self, column: usize) -> Option<crate::value::ColumnType> {
        self.output_type(column).column_type()
    }
    /// An output column's result type (EXPR-14): its declared type, or an
    /// untyped donor result's, which may be decided per value.
    pub(crate) fn output_type(&self, column: usize) -> crate::result_type::ResultType {
        self.output_types
            .get(column)
            .copied()
            .unwrap_or(crate::result_type::ResultType::UNKNOWN)
    }
    pub fn templates(&self) -> &[RowTemplate] {
        &self.templates
    }
    pub fn columns(&self) -> impl Iterator<Item = &Assignment> + '_ {
        self.columns.iter().map(|binding| &binding.assignment)
    }
    pub fn column_bindings(&self) -> &[ColumnBinding] {
        &self.columns
    }
    pub fn keys(&self) -> &[usize] {
        &self.keys
    }
    pub fn verifications(&self) -> &[Verification] {
        &self.verifications
    }
    pub fn conversion_handlers(&self) -> &[ConversionHandler] {
        &self.conversion_handlers
    }
    pub fn conversion_handler(&self, path: &str) -> Option<&crate::conversion::LiteralHandler> {
        self.conversion_sites
            .get(path)
            .map(|index| &self.conversion_handlers[*index].handler)
    }
}

#[cfg(test)]
mod admission_boundaries;
#[cfg(test)]
mod partitioned_execution;

mod execution;
pub use execution::{
    CheckRecord, CodelistObservation, Dataset, Division, Execution, ExecutionAttempt,
    ExecutionError, ExecutionEvent, ExecutionPhase, Partitioning, Resource, RowCountObservation,
    RowIdentity, TemplateRows,
};
