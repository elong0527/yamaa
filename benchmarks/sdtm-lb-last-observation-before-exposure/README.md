# Last Observation Before Exposure

**Goal:** flag the last laboratory record collected before first
study treatment for each subject, test, and specimen: `LBLOBXFL`.

**Input:** long-form Operational Data Model (ODM) data with one row
per collected item: a laboratory result, its collection date, or
its completion status. A small test dictionary (`lb_mapping.csv`)
translates result items into test codes and specimens. One
demographics row per subject carries the date of first study
treatment (`RFXSTDTC`), blank for a subject never treated.

**Variables:**

- `LBTESTCD` is the test code from the item dictionary; together
  with the specimen it defines the series the flag is assigned within.
- `LBSPEC` is the specimen from the item dictionary; a test measured
  in more than one specimen is flagged separately per specimen.
- `LBORRES` is the result as collected; missing on records that were
  not done.
- `LBDTC` is the collection date as collected.
- `LBSTAT` is the completion status as collected; `NOT DONE` on
  records without a result.
- `LBLOBXFL` is `Y` on the latest record with a result whose
  collection date falls before the subject's date of first study
  treatment; blank on every other record, and on every record of a
  subject with no date of first study treatment.

**Note:** this is the standard SDTM flag of the last result before
first study treatment, not the analysis baseline, which the
statistical analysis plan defines for each study. Records without a
result never carry the flag, even when they carry the latest date.
Dates compare at day precision and the collection must be strictly
before first treatment, so a record collected on the day of first
treatment does not qualify; of two results collected on the same
date, the one with the higher sequence number (`LBSEQ`) is flagged.
