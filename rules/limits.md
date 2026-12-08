# Resource limits

One fixed policy bounds what each operation admits, the same for every Python,
R and command-line call. These rules state the limits, how a refusal reads,
and what a partitioned run gives.

## Refusals

<a id="limit-1"></a>

### LIMIT-1. A size past a fixed limit refuses its operation as engine_rejected, naming the boundary, its limit and the observed size

A size or count past a limit of [LIMIT-2](#limit-2) refuses the operation that
reaches it as `engine_rejected`, citing no rule
([COLUMN-15](columns.md#column-15)), at the specification paths it concerns.
Its context holds `step`, the lifecycle step; `code`, the kind of boundary;
`resource`, the boundary's name; `limit`, the fixed maximum; and `actual`, the
observed size when it is known. The refusal stops the operation before its
later effects, and the findings completed before it are kept.

Fails: `engine_rejected`.
Evidence: `rust/tests/host-fixtures/cases.json::column-ceilings`, `rust/tests/host-fixtures/cases.json::pattern_beyond_the_compiled_size_limit`, `rust/tests/host-fixtures/cases.json::a_pair_relation_key_beyond_the_key_limit`, `rust/crates/yamaa-application/tests/file_workflow.rs::per_source_resource_and_decoder_limits_keep_original_facts_without_partial_diagnostics`.

`code` is `compiler_limit` for a declaration counted while a specification is
prepared, such as its keys, its source operands, its nesting depth or a
compiled pattern, and a code of its own for every other boundary, such as
`resource_limit` or `output_limit` for a file read or saved and
`execution_limit` for a text value a run builds.
`resource` names what was counted, such as `spec_bytes`, `source_bytes`,
`keys`, `text_bytes` or `regex_size`. A check reports the preparation
refusals a build reports, without reading any input record.

<a id="limit-2"></a>

### LIMIT-2. One fixed policy bounds each file, declaration, pattern and built text, and no dataset's rows, columns or cells

Each file, declaration, compiled regular expression and built text value is
admitted against the fixed maximum below at the boundary that owns it, before
it is kept or grown. No caller selects other limits, except the
archive-member, expanded-byte and XML-depth bounds that `read_odm()` and
`yamaa read-odm` take ([ODM-1](reference/odm.md#odm-1)); no budget is shared
between boundaries, and no limit depends on available memory. A dataset's
rows, columns and cells, and the inputs of one specification, have no fixed
maximum.

Fails: `engine_rejected`.
Evidence: `rust/tests/host-fixtures/cases.json::column-ceilings`, `rust/crates/yamaa-core/src/limits.rs::fixed_size_and_structure_boundaries_admit_the_edge_and_refuse_the_next_value`, `rust/crates/yamaa/tests/memory_inputs.rs::a_frame_without_columns_that_claims_records_no_memory_holds_refuses_the_run`, `rust/crates/yamaa-adapters/tests/table_sas_source.rs::a_small_file_cannot_decompress_to_more_than_the_source_byte_limit`, `rust/crates/yamaa-adapters/src/parquet_source/reader.rs::declared_sizes_past_the_source_limit_are_refused_before_they_are_held`, `rust/crates/yamaa-application/tests/file_workflow.rs::raw_schema_checks_keep_all_findings_and_public_checks_take_the_first_ten_thousand`, `rust/crates/yamaa-core/tests/schema_windows.rs::a_base_and_one_hundred_lookup_inputs_prepare_in_authored_order`, `rust/crates/yamaa-application/tests/fixtures/diagnostics/typed_csv_sources.json::one_hundred_and_one_typed_inputs_execute_through_the_file_route`.

| Boundary | Fixed maximum |
| --- | ---: |
| Each specification, schema, project, function, codelists or packaging-lock file | 8 MiB |
| Each encoded study source file | 10 GiB |
| Each saved output file | 10 GiB |
| Keys in one key or grouping declaration | 64 |
| Operands in one source selection | 64 |
| Links followed in one composition, each `parent` and each `include` entry | 8,192 |
| Compiled program of one regular expression | 10 MiB |
| One text value that `str_pad`, `str_decimal`, `str_template`, `str_replace` or `STR_JOIN` builds | 1 MiB |
| Findings in the final issue collection | 10,000 |
| YAML nesting depth | 64 |
| Expression, context and regular-expression nesting depth | 128 |

An input dataset, a named intermediate, an output dataset or the run report
holds what its source or derivation yields, and each input is bounded as a
file. A dataset that memory cannot hold is no limit. Where a run reserves
memory before it builds, as a counted relation reserves each record's count
([LOOKUP-29](lookup.md#lookup-29)), memory that refuses the reservation fails
the run as `engine_rejected` with `step` `execute` and `code` `allocation`, at
the path that asked for it when one did; elsewhere the process runs out of
memory. An input frame without columns claims its records without holding
them, so a run reserves what it builds for them first: the generated `ordinal`
field ([INPUT-3](inputs.md#input-3)), at `input.<dataset>.ordinal`, and the
records a row template drives on, which no path owns.

A MiB is 1,048,576 bytes and a GiB 1,073,741,824 bytes. A reader checks a
file's encoded size before keeping its bytes and its growth while reading; a
compressed SAS dataset is also refused when its live records times its row
length exceed the source file limit, a Parquet partition when the bytes its
pages decompress to do, or when its kept columns' slots and values, with the
levels and values of the column chunk being read, do, and an ODM document
when the text of its records does. A writer checks the saved file size before
extending it. Only the text the five verbs build counts against the
text limit ([TEXT-2](text.md#text-2)): text read from a source or copied is not
counted. A regular expression is refused when it compiles, never while it
matches ([TEXT-12](text.md#text-12)). The final issue collection keeps its
first 10,000 findings in their order.

## Partitioned runs

<a id="limit-3"></a>

### LIMIT-3. A build run over key-bounded partitions gives the whole-table run's result

Every Python, R and command-line build divides its driver input into
partitions of at most 624,640 records that never split a group of the
specification's first two declared keys, such as `STUDYID` and `USUBJID`, and
runs whole when it cannot divide it. A partitioned run gives the whole-table
run's rows, values, order, issues, run report and saved bytes. Partitions
change only what a run holds at once: as many partitions of a divided driver
input and their outputs as the thread limit derives together, and the whole
table elsewhere.

Fails: `engine_rejected`.
Evidence: `rust/tests/host-fixtures/cases.json::partitioned-default`, `rust/tests/host-fixtures/cases.json::longitudinal-capacity`, `rust/crates/yamaa/tests/partitioned_corpus.rs::partitioned_and_streamed_runs_reproduce_every_benchmark_without_project_functions`, `rust/crates/yamaa/tests/partitioned_reading.rs::every_partition_safe_shape_reads_a_driver_input_beyond_the_row_limit_by_partition`, `rust/crates/yamaa/tests/partitioned_lookups.rs::a_driver_input_beyond_the_row_limit_beside_a_lookup_input_runs_by_partition`, `rust/crates/yamaa/tests/partitioned_lookups.rs::a_lookup_into_another_input_divides_and_a_lookup_into_the_driver_input_does_not`, `rust/crates/yamaa/tests/partitioned_publication.rs::a_parquet_output_saved_in_partitions_that_divide_no_row_group_reads_back_as_the_whole_table`, `rust/crates/yamaa/tests/partitioned_publication.rs::the_output_of_a_sas_driver_beyond_the_row_limit_is_the_whole_table_runs`, `rust/crates/yamaa/tests/partitioned_confinement.rs::a_step_whose_records_no_partition_keeps_together_is_refused_unless_it_falls_back`.

A run divides only a CSV or Parquet driver input, and only when no step needs
the whole table. It reads every other input whole first, and every partition
reads it. A step needs the whole table when what it reads crosses partitions: a
window, aggregate, grouped row template or key grain whose grouping omits a
partition key; a named intermediate or implicit join over the driver input, a
named intermediate with `derivations`, a pair relation, a counted relation or
`SELF` rows; a check that reads a named intermediate or implicit join; or a
project function.
Anywhere else, a lookup into another input by its `key`, a qualified source
read or an intermediate over it that derives nothing reads records no partition
produces or changes, so it divides. A specification that declares one
key partitions by it. A run of one key group longer than 624,640 records is a
partition of its own. The driver input runs as one partition when a row
template that reads it record by record does not copy each partition key
unchanged from one driver field, or when key values recur after their run of
records has ended. A window grouped by `[USUBJID, PARAMCD]` in a specification
keyed `[STUDYID, USUBJID, ...]` omits `STUDYID` and runs whole; grouped by
`[STUDYID, USUBJID, PARAMCD]`, it divides.

A divided driver input is decoded one partition at a time, and its output
saved as CSV or Parquet one partition after another: a CSV output with the
whole-table write's bytes, and a Parquet output reading back as the
whole-table write does. A SAS, ODM or Dataset-JSON input and its output, each
input other than the driver input, and the input and output of a run with a
step that needs the whole table are held whole. So a run whose steps group by
subject holds a CSV or Parquet input of any number of records a few partitions
at a time, as many as derive at once. Its memory grows with the thread limit,
and at the default a partitioned run can hold more at its peak than the same
data run whole. When memory is the constraint, a thread limit of 1,
`--threads 1` or `threads = 1`, holds one partition at a time.

A Rust embedder's engine runs every build whole unless it sets
`EngineOptions::with_partitions`. Without the whole-table fallback, a step that
needs the whole table refuses the run as `engine_rejected` with `step`
`execute` and `code` `partition_global` at that step's path.
