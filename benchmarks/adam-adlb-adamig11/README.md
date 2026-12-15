# Compare laboratory results with baseline with ADaMIG 1.1

Goal: Derive the analysis date and the baseline flag, carry the baseline
value and compute the change for each laboratory result.

Input: SDTM laboratory results collected with a date and time, and
subject-level treatment dates and names.

Variables:

- `PARAMCD` and `PARAM` identify alanine aminotransferase; `PARAM` names
  its unit, U/L.
- `ADT` is the date part of the collection date and time, a numeric date,
  and `ADY` is its day relative to first treatment, with no day zero.
- `TRT01A` carries the subject's treatment.
- `AVAL` retains the standardized result.
- `ABLFL` is `Y` on the latest result with a value on or before the first
  treatment date, the baseline the analysis plan defines; empty on every
  other record.
- `BASE` repeats the baseline value for the subject and parameter.
- `CHG` is the result minus baseline on every record other than the
  baseline record, a screening result before baseline included; it is
  absent on the baseline record and when baseline is absent.

Note: `project.yaml` declares ADaMIG 1.1. The data-definition document
records that guide and points to the SAS Transport version 5 dataset.
