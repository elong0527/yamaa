# Benchmark examples

Each benchmark pairs a yamaa specification with small inputs and an exact
expected output or error. The fixtures support human review, automated tests,
and AI-assisted implementation.

Fixtures use CSV to stay easy to review and are not duplicated in Parquet.
Every `sdtm-*` and `adam-*` input is CSV, so those cases test a derivation and
not a file format; reading Parquet, ODM XML or a SAS file is tested by a
`schema-*` case, and refusing one by a `negative-*` case.
Production artifacts should use `parquet` unless they must be reviewable as CSV.

`odm.csv` is a tabular projection of ODM clinical data, not an ODM exchange
document itself. Its fields map to the official
[CDISC ODM 2.0 clinical-data schema](https://github.com/cdisc-org/DataExchange-ODM/tree/main).
An `odm.xml` input is an ODM 1.3 or 2.0 document itself, which a 1.0
specification reads directly into the same fields, as
[`schema-source-odm-xml`](schema-source-odm-xml/) shows.

Start with [`sdtm-dm-basic`](sdtm-dm-basic/) for direct mapping,
[`sdtm-lb-findings`](sdtm-lb-findings/) for row construction, and
[`adam-adlb-bds`](adam-adlb-bds/) for a BDS derivation.

## Lifecycle

Each `benchmark.yaml` declares the review state; dashboards render its badge:

- `draft`: first commit.
- `reviewed`: has discussion comments or GitHub issues.
- `finalized`: human decision to finalize.

## Frozen sets

From 1.0.0, each final release freezes this folder at its tag: `benchmarks/` at
`yamaa-v1.0.0` is the benchmark set of 1.0.0. The set holds every case in the
state its `benchmark.yaml` declares, drafts included, so being in it does not
mean that a case has been reviewed. The tag is the only record; no copy is kept
in the repository.

Continuous integration runs the set of the newest 1.x release, from its tag, on
the current engine in Python and R, and requires the results that release
expected (`tools/conformance/released.py`). The cases on main stay free to
change. A reviewed defect fix that changes a frozen result is listed in
`tools/validation/interface_exceptions.yaml`.

The Harbor tasks built from the set are frozen on Harbor Hub under the same
version ([guide](../evaluations/harbor/README.md#release-snapshots)).

To save a release's set as an archive:

```sh
git archive --output yamaa-1.0.0-benchmarks.zip yamaa-v1.0.0 benchmarks
```

## Benchmarks

No index table is committed; the case directories are the index. The
[benchmark gallery](https://elong0527.github.io/yamaa/benchmark/) on the project
site lists every case with its derivation, lifecycle and public host entries,
and `tools/benchmark_docs/build_index.py` prints the full Markdown
index locally.

Each active case uses the same public Python and R plan. Actual passing
coverage is gated by the native run: every active benchmark must pass on
every lane.
