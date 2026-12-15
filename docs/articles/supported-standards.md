# Supported standards

yamaa generates clinical and nonclinical datasets, Define-XML metadata, and
SAS Transport version 5 or Dataset-JSON 1.1 files, in its single-object or its
newline-delimited form, for the implementation guides below: a section's
`transport` chooses `xpt`, `dataset_json` or `dataset_ndjson`
([Create define.xml and submission datasets](api.md#create-definexml-and-submission-datasets)). A study
declares its guide explicitly and supplies the dataset content, terminology
and analysis rules that follow that guide.

## Clinical guides

| Model | Implementation guide versions | Minimum supported pair |
| --- | --- | --- |
| SDTM | 3.3, 3.4 | SDTM 1.7 / SDTMIG 3.3 |
| ADaM | 1.1, 1.2, 1.3 | ADaM 2.1 / ADaMIG 1.1 |

SDTMIG 3.4 uses SDTM 2.0. Every listed ADaMIG version uses ADaM 2.1.
The minimum-version badges refer to this finite list of published guides;
a future version needs its own compatibility checks before joining it. The
list states what yamaa is tested with and does not limit what a project
declares ([Declared versions](#declared-versions)).

For example, a project can select the minimum guides independently:

```yaml
yamaa: "1.0"
type: project
study:
  id: STUDY01
  name: STUDY01
  description: Clinical study
  protocol_name: STUDY01
sdtm:
  specs: [sdtm/dm.yaml]
  standards:
    - {name: SDTMIG, version: "3.3", status: Final}
  define: sdtm/define.xml
  transport: xpt
adam:
  specs: [adam/adsl.yaml]
  standards:
    - {name: ADaMIG, version: "1.1", status: Final}
  define: adam/define.xml
  transport: xpt
```

An `adam` section may also declare analysis results metadata, which its
Define-XML document carries as Analysis Results Metadata 1.0 for Define-XML
under either Define-XML release
([Analysis results](schema-intro.md#analysis-results)).

Define-XML and controlled-terminology releases are separate choices. An
older implementation guide can use Define-XML 2.1; selecting SDTMIG 3.3 or
ADaMIG 1.1 does not require Define-XML 2.0 or a terminology release from the
guide's publication year. The project codelist sources declare the
terminology releases the study actually uses.

## Nonclinical guide

| Model | Implementation guide version | Supported pair |
| --- | --- | --- |
| SEND | 3.1.1 | SDTM 1.5 / SENDIG 3.1.1 |

SENDIG 3.1.1 uses SDTM 1.5. A nonclinical project lists its specifications,
each declaring `model: SEND`, in its own `send` section, which composes its
own Define-XML document:

```yaml
send:
  specs: [send/bw.yaml]
  standards:
    - {name: SENDIG, version: "3.1.1", status: Final}
  define: send/define.xml
  transport: xpt
```

SEND datasets take the tabulation classes, roles and core designations of
SDTM. An origin's source is optional under SEND, since a nonclinical study
identifies its test facility in its trial summary, so a value the facility
collected needs no annotated case report form.

## Declared versions

yamaa records a declared version as written and never checks it. A guide's
`version` in a section's `standards`, and a terminology's `version` in a
codelist source's `standard`, take any nonempty text. A Define-XML 2.1
document writes that text unchanged as the `Version` of each `def:Standard`,
so a guide version outside the lists above, such as SDTMIG `9.9`, or a
CDISC/NCI terminology version that is not a package date, such as
`2023-12-51`, is published as declared. A Define-XML 2.0.0 document writes
only the first guide's version, as its `def:StandardVersion`, and no
terminology version.

No engine behaviour depends on the declared guide version. Supporting a guide
means writing its name and version to the document and generating what the
study's own specifications declare. Check each declared version against the
guide's or terminology package's publication, and the document against the
catalog of [FDA submission use](#fda-submission-use), before submitting it.

## Compatibility coverage

The independently authored benchmarks compare derived rows, complete
Define-XML documents and XPT v5 bytes. The shared qualification readers run
them through the Python and R hosts. XPT expectations come from an
independent encoder of the public transport layout and are also read with
an independent reader. The generated XML is checked against CDISC's XSD.

| Guide | Benchmark | What it exercises |
| --- | --- | --- |
| SDTMIG 3.3 | [Demographics](https://elong0527.github.io/yamaa/benchmark/sdtm-dm-sdtmig33.html) | A subset of DM: identifiers, `RFSTDTC` and demographics, without arm, death or other reference-date variables; a missing reference date; numeric and text transport |
| SDTMIG 3.3 | [Subject visits](https://elong0527.github.io/yamaa/benchmark/sdtm-sv-sdtmig33.html) | The 3.3 visit layout, fractional visit numbers, a visit spanning days and an unplanned visit |
| SDTMIG 3.3 | [Morphology](https://elong0527.github.io/yamaa/benchmark/sdtm-mo-sdtmig33.html) | The MO domain of 3.3, decommissioned in 3.4, with collected and standardized findings and timing roles |
| ADaMIG 1.1 | [Subject-level analysis](https://elong0527.github.io/yamaa/benchmark/adam-adsl-adamig11.html) | Subject keys, treatment metadata, numeric dates and datetimes, and display formats |
| ADaMIG 1.1 | [Laboratory analysis](https://elong0527.github.io/yamaa/benchmark/adam-adlb-adamig11.html) | BDS parameters, analysis dates from collected date-time text, subject-level treatment joins, relative days, a derived baseline flag, repeated baseline, change and absent baseline |
| ADaMIG 1.1 | [Adverse-event analysis](https://elong0527.github.io/yamaa/benchmark/adam-adae-adamig11.html) | Occurrence data, partial onset times, imputation flags and numeric analysis date/time transport |
| ADaMIG 1.2 | [Subject-level analysis](https://elong0527.github.io/yamaa/benchmark/adam-adsl-adamig12.html) | An explicit intermediate guide declaration with the same date/time transport contract |
| SENDIG 3.1.1 | [Body weights](https://elong0527.github.io/yamaa/benchmark/send-bw-sendig311.html) | A nonclinical findings domain, routine and terminal weighings, standardized numeric results and unsourced collected origins |

The existing submission benchmarks retain SDTMIG 3.4 and ADaMIG 1.3
coverage. The new examples select the older content directly: MO is a 3.3
domain that SDTMIG 3.4 decommissioned, and the 3.3 SV example carries no
3.4-only visit variables.

This is generation and export compatibility. The engine checks the study's
declared metadata and verifications; it does not contain the full catalog
of every guide's domain, variable and business rules. From 1.0.0, a new
conformance check arrives only as an opt-in, through a new optional field,
never as a new refusal or a new run-report row for a file that an earlier
1.x release admitted, as the
[stability contract](https://github.com/elong0527/yamaa/blob/main/rust/interface/README.md#stability-contract) says. Study teams
validate their complete submission against the selected guide and
applicable FDA rules. Changing the guide declaration alone does not convert
newer content into a conforming older dataset.

## FDA submission use

The minimum pairs above are supported clinical options in FDA Data
Standards Catalog v11.0, which also lists SENDIG 3.1.1 for nonclinical
studies. FDA eligibility depends on the study start date, submission type
and reviewing center. See the current
[FDA catalog](https://www.fda.gov/regulatory-information/search-fda-guidance-documents/data-standards-catalog)
and [study-data requirements](https://www.fda.gov/industry/study-data-standards-resources/study-data-submission-cder-and-cber)
when planning a submission.

CDISC's [SDTMIG 3.3](https://www.cdisc.org/standards/foundational/sdtmig/sdtmig-v3-3),
[SENDIG 3.1.1](https://www.cdisc.org/standards/foundational/send/sendig-v3-1-1)
and [ADaM compatibility table](https://www.cdisc.org/standards/foundational/adam)
identify the underlying models and applicable companion documents. Their
errata and the selected occurrence-data guide remain part of the study's
standards assessment.

Reproduced metadata remains available for older received
declarations. Its literal metadata does not establish generation support
for every version string it can record.
