# Severity Correction

**Goal:** derive `ASEV` (analysis severity) and `ASEVN` (its numeric
rank) for each adverse event (AE) in the Analysis Data Model (ADaM)
adverse event analysis dataset (ADAE), applying an approved severity
correction.

**Input:** collected AE records carrying the study, subject, and
event sequence identifiers and the reported severity `AESEV`, in the
SDTM controlled terminology (`MILD`, `MODERATE`, `SEVERE`).

**Variables:**

- `ASEV`: analysis severity, the reported severity unless an
  approved correction reassigns the event it covers to `SEVERE`. An
  event with no reported severity and no applicable correction
  leaves `ASEV` empty.
- `ASEVN`: numeric rank of `ASEV`: `1` (`MILD`), `2` (`MODERATE`)
  or `3` (`SEVERE`). An event with no `ASEV` value has no rank.

**Note:** `ASEVN` reflects the corrected `ASEV`, so a corrected
event carries both the corrected severity and its matching rank. A
correction also applies to an event with no reported severity,
supplying the value rather than leaving it empty.
