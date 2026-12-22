# Row construction

Row templates construct the output rows from declared input records or groups.
Without row templates, the output rows are the distinct key combinations of the
base records.

## Row templates

<a id="row-1"></a>

### ROW-1. Each row template has a unique id and builds its rows from one declared driver

Each row template has an `id` unique within `rows` and builds output rows from
one driver, named by its `dataset`: a declared input dataset or an eligible
named intermediate. When `input` declares exactly one dataset, a row template
that omits `dataset` builds from that dataset. When `input` declares more than
one, every row template must state `dataset`.

Fails: `driver_unavailable`, `duplicate_identifier`.
Evidence: `rust/crates/yamaa-core/tests/fixtures/diagnostics/preflight.json::row_templates_report_derivation_construction_and_template_refusals_in_that_order`, `rust/crates/yamaa-core/tests/fixtures/diagnostics/preflight.json::a_repeated_row_template_id_is_refused_at_the_path_both_share`, `rust/crates/yamaa-application/tests/fixtures/preflight.tsv`, `schema-rows-override`.

An omitted driver when no single input is implied, or a driver that names
neither a declared input nor a named intermediate, fails validation with
`driver_unavailable` at the row template's `dataset` field, naming the row and
its written driver, or missing when it is omitted. An intermediate's
eligibility is checked separately under [ROW-2](#row-2).

<a id="row-2"></a>

### ROW-2. An intermediate drives rows only when it reads an input and exposes typed fields

A named intermediate used as a row template's `dataset` exposes its source-only
filtered records, in source order, its `derivations` complete, read through its
qualifier as the current driver record, not through a keyed lookup. It must
read an `input` dataset, declare none of `key`, `between`, `order_by`, `keep`,
`nearest`, `pivot`, `absent` and `require_match`, and expose derived fields
each of one column type ([EXPR-14](expressions.md#expr-14)). A pair relation
([LOOKUP-27](lookup.md#lookup-27)) drives rows as an input does: it reads
inputs through its sides, and its `key` matches its sides, not the current row.

Fails: `invalid_intermediate_driver`, `unknown_intermediate_driver_type`.
Evidence: `rust/crates/yamaa-core/tests/fixtures/diagnostics/intermediates.json::an_intermediate_that_drives_row_templates_declares_no_key`, `rust/crates/yamaa-core/tests/fixtures/diagnostics/intermediates.json::a_driving_intermediate_field_whose_type_is_decided_per_value_has_no_layout`, `rust/crates/yamaa-core/tests/relations_reference_scope.rs::a_driving_intermediate_exposes_each_derived_field_as_its_one_result_type`, `rust/crates/yamaa-application/tests/fixtures/row_intermediate_reference.json`, `rust/crates/yamaa-application/tests/fixtures/diagnostics/project_functions.json::a_callback_derived_field_drives_rows_with_its_declared_result_type`, `schema-intermediate-driver-columns`, `schema-lookup-inner-join-pairs`, `rust/crates/yamaa-application/tests/fixtures/diagnostics/intermediate_driver_columns.json`.

The intermediate's `columns` list, when present, limits the fields the row
template may read; otherwise all stored and derived fields are visible. Its
filter may read only its own donor fields and earlier derived names. Its
derivations may also read the records other intermediates select for each
donor under [LOOKUP-16](lookup.md#lookup-16). Neither its filter nor
its derivations may reference a current row. An ineligible intermediate fails
as `invalid_intermediate_driver` at the row template's `dataset` field.

An exposed derived field has a column type when it is typed, or when its
expression's result type under [EXPR-14](expressions.md#expr-14) is one
column type; a `source` reading another intermediate's column under
[LOOKUP-16](lookup.md#lookup-16) has that column's type. A `case` selecting an
`int` or a `str` and a Boolean literal have none, and an exposed derived
field without one fails row-driver validation as
`unknown_intermediate_driver_type`.

A record relation, an intermediate another intermediate names as its
`dataset`, exposes the records a row template driving on it reads, so it
obeys this rule ([LOOKUP-3](lookup.md#lookup-3)), and may drive row templates
as well.

A row template driving on a pair relation reads its records as it reads an
input's: each record, a matching pair, builds one candidate row, its fields
are the relation's exposed derivations, read through the relation's id, and
the row template may group them. The sides of a pair relation are read as a
driver intermediate is, so a side that names an intermediate obeys this rule
([LOOKUP-27](lookup.md#lookup-27)). A counted relation drives rows as a pair
relation does, and its `dataset` is read as a pair relation's side is
([LOOKUP-29](lookup.md#lookup-29)).

The row template's own `derivations` read every field the intermediate exposes,
derived fields included. A column-level derivation completed for the rows the
intermediate builds reads each row's driver record from the input the
intermediate reads, where no derived field exists, so this engine does not
support it reading a derived field, by itself, in a window order or in an
imputation bound, nor reading the driver beside a qualified aggregate. Each
fails as `unsupported_operation` ([COLUMN-15](columns.md#column-15)) at the
column's derivation before any input is read, its `hint` naming the remedy:
derive the field into a column in each row template the intermediate drives,
then read that column. A column-level window or aggregate that reads the column
keeps its scope over every row template's rows, which moving the window or
aggregate itself into each row template would narrow to that row template's
rows.

```yaml
rows:
  - id: all
    dataset: DRV
    derivations:
      SCALED: DRV.SCALED_SRC
```

<a id="row-3"></a>

### ROW-3. A row template without group_by is record-driven and builds one candidate row per driver record

A row template has one of two modes. Without `group_by` it is record-driven:
its `filter`, when present, evaluates against each driver record's candidate
row after that record's derivations that do not read a window result, and reads
the candidate's derived columns and lookup state. Every driver record whose
`filter` is `TRUE` produces one candidate row; `FALSE` or `UNKNOWN` discards the
record before the window pass.

Evidence: `schema-row-templates`, `schema-rows-cutoff-date`, `rust/crates/yamaa-application/tests/fixtures/row_filters.json`.

A row template with `group_by` is group-driven under [ROW-4](#row-4).
[ROW-6](#row-6) limits what a filter may name, and
[COLUMN-9](columns.md#column-9) fixes which of the values it reads are
complete.

<a id="row-4"></a>

### ROW-4. A row template with group_by builds one candidate row per group of driver records, then filters it

With `group_by` a row template is group-driven. `group_by` is a non-empty list,
without repeats, of qualified variables of the row template's driver. Each
variable's type defines equality, and missing values equal missing values.
Every group produces one candidate row. For each group, every row derivation is
evaluated once and completes stages 1 to 3 of [COLUMN-8](columns.md#column-8);
then the `filter`, when present, reads the candidate's completed unqualified
columns, and the candidate is appended only when the result is `TRUE`.

Fails: `invalid_field_type`, `unknown_field`.
Evidence: `schema-row-templates`, `schema-lifecycle`, `adam-adpp-accumulation-ratio`, `rust/crates/yamaa-application/tests/fixtures/diagnostics/specification_runs.json::row_group_declarations_and_shared_scope_keep_authored_diagnostics_for_an_empty_group`, `rust/crates/yamaa-application/tests/fixtures/diagnostics/specification_runs.json::row_group_declarations_and_shared_scope_keep_authored_diagnostics_for_a_repeated_variable`, `rust/crates/yamaa-application/tests/fixtures/diagnostics/specification_runs.json::row_group_declarations_and_shared_scope_keep_authored_diagnostics_for_an_unqualified_variable`.

[Values](values.md) defines equality for strings. Groups follow the
position of their first driver record, and driver order is kept within each
group. `FALSE` or `UNKNOWN` suppresses the candidate. A grouped `filter` thus
filters after a group reduction, while an ungrouped `filter` gates each driver
record's candidate row after its prewindow derivations ([ROW-3](#row-3)).

An empty or repeated `group_by` fails as `invalid_field_type`. A `group_by`
variable not qualified to the row template's driver fails as `unknown_field`.

A grouping field the input does not store is derived first: a named
intermediate that drives the row template ([ROW-2](#row-2)) derives it onto
each of its records, and `group_by` names it through the intermediate's
qualifier like a stored field, as `adam-adpp-accumulation-ratio` groups by an
arm and a visit its intermediate derives. A grouped row template adds rows; an
unqualified aggregate ([LOOKUP-18](lookup.md#lookup-18)) instead broadcasts one
value to every constructed row of its partition and adds none.

<a id="row-5"></a>

### ROW-5. A grouped row derivation reads a driver field only as a group key or through an aggregate

During group-driven row construction, a source variable of the row template's
driver is a scalar only when that exact qualified variable occurs in the row
template's `group_by`. An aggregate expression may instead reduce the input
records of the current group. Other row expressions consume group keys,
literals, earlier row-derived columns, or a record lookup with already-complete
matching values, in dependency order.

Fails: `ungrouped_driver_field`.
Evidence: `negative-row-window-ungrouped`, `negative-row-ungrouped-second-template`, `rust/crates/yamaa-application/tests/fixtures/binding_diagnostics.tsv`, `rust/crates/yamaa-application/tests/fixtures/diagnostics/check_row_scopes.json`, `rust/crates/yamaa-core/tests/fixtures/diagnostics/binding.json::a_grouped_row_reads_a_driver_field_outside_its_group_by_only_through_an_aggregate`.

The aggregate reduces the group under
[Expressions](expressions.md) and
[Formulas](formulas.md). A grouped row derivation reading a
non-grouped source variable without an aggregate fails as
`ungrouped_driver_field`, naming the variable, the row template and that row
template's driver.

<a id="row-6"></a>

### ROW-6. A row filter names only columns its row template derives, and only values complete at its phase

An ungrouped row template's `filter` reads the candidate row's derived columns
and lookup state. It fails when it names a column the row template does not
derive, and fails validation when it names a column whose derivation reads a
window result, directly or through a lookup match: the filter evaluates before
the window pass. A grouped row template's `filter` fails when it names a
qualified variable or a column not derived by that row template.

Fails: `phase_boundary`.
Evidence: `rust/crates/yamaa-application/tests/fixtures/row_filters.json`, `rust/crates/yamaa-core/src/specification/types/tests.rs::a_deferred_lookup_match_has_its_authored_filter_phase_witness`.

A qualified grouped-filter reference or an unqualified filter reference outside
the row template's derivations fails with `phase_boundary`, naming the row,
identifier, available phase and required filter phase.

To keep rows by a value the window pass completes, such as a sequence number
counted over every row template, declare `output.filter`, which reads the
completed rows ([OUTPUT-13](output.md#output-13)).

## Rows and their order

<a id="row-7"></a>

### ROW-7. Row templates are ordered sections, and each retained driver record or group yields one row

When `rows` is present, row templates construct the rows. Each row template is
one section, and each driver record or group its `filter` retains yields one
row. Sections are appended in specification order; a record-driven section
keeps driver record order and a group-driven section keeps first-occurrence
group order. Every output row is a declared input's record, a pair of such
records, or such a record at one number of its declared count; a row template
repeats no candidate, and drives on pairs
([LOOKUP-27](lookup.md#lookup-27)) or counted records
([LOOKUP-29](lookup.md#lookup-29)).

Evidence: `schema-row-templates`, `adam-adex-uncollected`, `schema-lookup-inner-join-pairs`, `adam-adaecm-related-pairs`, `schema-lookup-inner-join-counted-rows`, `schema-lookup-repeat-rows`, `schema-rows-full-outer-join`.

A row template builds no more rows than its driver has records. A source
value may decide whether a written row template keeps one candidate; it
cannot create more rows. Rows finer than input records come from the relation
a row template drives on, only as this rule permits.

A pair of records is a record of a pair relation: one record of each of two
declared relations whose key values are equal ([LOOKUP-27](lookup.md#lookup-27)).
The pairs are bounded by the records of the two relations, so no count read
from the data yields a row beyond them, and the partner's key joins the output
`keys`, so [OUTPUT-3](output.md#output-3) still checks every row's identity. A
lookup never multiplies rows ([LOOKUP-10](lookup.md#lookup-10)): reading one of
several partners with `order_by` and `keep` builds one row, not one for each
partner.

A record at one number of its count is a record of a counted relation: a
record of a declared relation, once for each whole number from 1 to the count
its own values give ([LOOKUP-29](lookup.md#lookup-29)). The specification
declares the count and the record gives its value, a missing or negative
count fails the run, and no fixed limit bounds the rows
([LIMIT-2](limits.md#limit-2)). The number joins the output `keys`, so
[OUTPUT-3](output.md#output-3) still checks every row's identity.

When the required artifact has one row per observation or planned event, an
input dataset must contain one input record per required row.
Expected-but-uncollected rows use an explicit planning relation at those keys
and may be enriched from collected relations through record intermediates.
One row for each unit of a count a record holds, such as each administration
of an exposure record, is a record of a counted relation. Expansion that
neither a declared count nor a declared relation states, such as one row for
each item of a delimited value, happens upstream, and the expanded records
enter the specification as ordinary input.

A count is built as pairs instead when the numbers come with more than their
value, such as each day's label: the record pairs with a declared relation of
consecutive whole numbers, one record for each, and a `filter` keeps each
pair up to the record's own number ([LOOKUP-27](lookup.md#lookup-27)). That
relation's records bound the rows, and no condition reports a record they do
not cover: one whose number is past the relation's last is in fewer pairs
than it stands for, one whose number is missing or below the relation's first
is in none, and a number the relation leaves out is a row left out of every
record that spans it. Only the specification can state the cover, in two
parts. The paired side reads the relation's record at its own number through
a lookup that declares `require_match: true`
([LOOKUP-16](lookup.md#lookup-16), [LOOKUP-24](lookup.md#lookup-24)), and the
`filter` keeps the pairs up to the number that read gives, so a record whose
number the relation does not hold fails the run as `unmatched_key` before any
row is built. That lookup reads one record of the relation and none below it,
so the built rows carry the rest: a `range` keeps each row's number from the
first ([CHECK-7](verification.md#check-7)), the `filter` keeps it up to the
record's own, the output `keys` keep the numbers of one record distinct, as
the next paragraph states, and an `assert` that each record builds as many
rows as its number ([CHECK-12](verification.md#check-12)) then admits only
every number once. The run then fails for any record whose numbers the
relation leaves out, repeats or extends below the first, and a relation is
not checked beyond the numbers its records span.
`schema-lookup-inner-join-counted-rows` shows both parts.

One row for every key that any of several relations holds, with each
relation's values where it holds a record, is one row template for each
relation, when each relation holds at most one record for a key. Each row
template after the first keeps only the driver records whose key no earlier
row template's relation holds: it reads that relation's key, which a lookup
answers with missing when the relation holds no record
([LOOKUP-24](lookup.md#lookup-24)), and its `filter` keeps the record when
every such read is missing. Every key then builds one row, from the first
relation that holds it, so a missing value in a record that is present never
repeats its key. An `output.order_by` that lists every output key orders the
rows the same whichever relation the row templates read first
([OUTPUT-11](output.md#output-11)); rows equal on every order term keep their
construction order, which follows the row templates
([VALUE-23](values.md#value-23)).
A relation that holds two records for one key does not combine them: a lookup
that reads it fails with `multiple_matches` ([LOOKUP-10](lookup.md#lookup-10)),
and its own row template builds a row for each, which the output `keys`
reject ([OUTPUT-3](output.md#output-3)).

The built rows must still match the `keys`: repeating a key combination fails
at the output gate under [OUTPUT-3](output.md#output-3). A
`filter` states which rows the artifact carries, never which input record
represents a key combination. A row template that keeps one of several driver
records with one key combination still writes one row per key combination; the
specification omits `rows` instead.

## Rows without row templates

<a id="row-8"></a>

### ROW-8. Without row templates, the output rows are the distinct key combinations of the base records

The `keys` state the output row identity and must be declared. When `rows` is
absent or empty, row construction derives the distinct combinations of `keys`
over the input records, in first-appearance order, and that key table is the
output row set. Root `base` names the input dataset that supplies those
records; it is required unless `input` declares exactly one dataset, which then
supplies them.

Fails: `driver_unavailable`.
Evidence: `sdtm-se-subject-elements`, `schema-window-key-records`, `schema-window-key-odm-records`, `rust/crates/yamaa-core/tests/fixtures/diagnostics/preflight.json::without_row_templates_two_inputs_need_a_base`, `rust/crates/yamaa-core/tests/fixtures/diagnostics/preflight.json::preparation_reports_column_name_key_and_base_refusals_in_that_order`, `rust/crates/yamaa-application/tests/fixtures/diagnostics/row_scopes.json`.

The key table is standalone: it has one row per unique key combination and no
link back to the input records. The input records a key combination was
derived from decide its column values and never how many rows the artifact
carries.

A key derived by a window numbers the base records themselves, so each
retained record is its own key combination and builds one row. Every column
derivation then reads that one record, whatever operation reads it, as a
record-driven row template's derivation reads its driver record: a flag, a
`case` condition, `first_available`, a project function argument, and an
`odm` read, whose scope is the record's own item group occurrence
([NAME-10](names.md#name-10)).

A specification with absent or empty `rows` and no default input dataset fails
validation with `driver_unavailable` at `base`. The default is root `base`, or
the single declared dataset when `base` is omitted. An explicit `base` must
name a declared input dataset even when `rows` is present; an undeclared `base`
fails with the same condition and path, naming the written dataset. Both
record a missing `row` in their context, and an unavailable implicit default
also a missing `dataset`.

<a id="row-9"></a>

### ROW-9. A root filter selects base records before the distinct-keys step and reads only base fields

A root `filter` is the filter-only row template lifted to root. When `rows` is
absent, it selects the base input records for row construction before the
distinct-keys step of [ROW-8](#row-8). It reads only the base driver's fields
and evaluates before any derivation. A root `filter` declared together with
`rows` fails.

Fails: `phase_boundary`, `conflicting_row_construction`.
Evidence: `adam-adtte-dor`, `adam-adrs-response-records`, `rust/crates/yamaa-core/tests/fixtures/diagnostics/preflight.json::a_root_filter_reads_no_derived_column`, `rust/crates/yamaa-core/tests/fixtures/diagnostics/preflight.json::row_templates_report_derivation_construction_and_template_refusals_in_that_order`.

The base driver is the declared `base`, or the single declared dataset when
`base` is omitted. Unlike an ungrouped row template's `filter`
([ROW-3](#row-3)), a root `filter` reads only the base driver's fields. Like
any row template filter, it states which rows the artifact carries, never which
input the column derivations read. A constant that the specification states,
such as a data cutoff date, can therefore be written once for both only as an
internal column that a row template's `filter` reads, as in
`schema-rows-cutoff-date`. Explicit row templates and the lifted filter
cannot both drive row construction: a root `filter` with `rows` fails as
`conflicting_row_construction`.
