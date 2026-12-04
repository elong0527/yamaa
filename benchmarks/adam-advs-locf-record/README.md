# Carry one observed record to each planned visit

**Goal:** give each planned visit the result, date, and source sequence
number (`AVAL`, `ADT`, `SRCSEQ`) of one observation carried forward to
it, and mark a value carried from an earlier visit (`DTYPE`).

**Input:** the planned analysis visits per subject and parameter, and
the collected vital signs observations, each flagged as selected for
analysis or not.

**Variables:**

- `PARAM` is the parameter label with its unit, such as `Systolic
  Blood Pressure (mmHg)` for `SYSBP`.
- `AVISITN` identifies the planned analysis visit.
- `AVAL` is the latest non-missing result selected for analysis at or
  before that visit, within the same subject and parameter. A result of
  zero counts as a collected result. With no such result it is missing.
- `ADT` and `SRCSEQ` are the date and the vital signs sequence number
  (`VSSEQ`) of that same observation. A missing date stays missing even
  when an earlier observation has a date.
- `DTYPE` is `LOCF` when the observation comes from an earlier visit,
  so the value is carried forward; blank when it comes from the planned
  visit itself or there is no value.

**Note:** the latest observation is the one with the highest visit
number, then the highest sequence number within that visit.
