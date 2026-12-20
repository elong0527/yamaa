# Value-Level Metadata

**Goal:** build one record per collected glucose and creatinine
result, with per-test submission metadata: each `LBTESTCD` value
gets its own codelist for `LBORRESU`, overriding the shared
column-level codelist.

**Input:** long-form Operational Data Model (ODM) rows, one row
per collected item, with the collected entry in the value field.
Glucose rows carry one item, creatinine rows carry another, and
the collection date rides along in the same visit group.

**Variables:**

- `LBSEQ` numbers each subject's records by collection date, then test
  code, so creatinine comes before glucose on the same day.
- `LBTESTCD` is `GLUC` for glucose rows and `CREAT` for
  creatinine rows.
- `LBTEST` is `Glucose` when the test code is `GLUC` and
  `Creatinine` when it is `CREAT`.
- `LBORRES` is the collected entry, kept exactly as reported.
- `LBORRESU` is `mg/dL` for every record, assigned by the sponsor:
  the column and each test code name that one origin. Each test code
  names its own codelist: glucose records the glucose codelist,
  creatinine records the creatinine codelist.
- `LBSTRESN` is the numeric form of the collected entry; missing
  when the entry is not a number.
- `LBSTRESU` is `mg/dL` for every record.
- `LBDTC` is the collection date from the same visit group.

**Note:** a test with no collected entry produces no record, so the
records are only results actually reported. The records are sorted by
subject and sequence number. The per-value submission metadata is
validated when the specification loads and leaves the data unchanged.
It is published in the data-definition document `define.xml`, composed
beside the data with the exchange file `lb.json` that it points at:
`LBORRESU` keeps the shared codelist and its one origin, and refers to
a value list with one entry per test code, each selected by its
`LBTESTCD` value and naming its own codelist.
