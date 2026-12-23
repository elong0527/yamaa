# Baseline from the First Observed Pre-Dose Vital-Sign Result

**Goal:** flag each subject's first observed result before treatment
for a vital-sign parameter as the baseline record (`ABLFL`), and give
its value as the baseline (`BASE`) on every record of the subject and
parameter.

**Input:** vital-sign records keyed by subject, parameter code, and
visit number, in no particular visit order, each carrying the
measurement date and the collected numeric result, plus subject-level
analysis (ADSL) rows carrying the date of first study treatment. A
visit with no collected result still has a record.

**Variables:**

- `PARAM`: the parameter label with its unit, such as `Systolic Blood
  Pressure (mmHg)` for `SYSBP`.
- `AVISITN`: the visit number of the measurement.
- `ADT`: the measurement date.
- `TRTSDT`: the subject's date of first study treatment.
- `AVAL`: the collected numeric result, blank when the visit has
  no collected result.
- `ABLFL`: `Y` on the subject's first visit, by visit number, with a
  collected result dated on or before `TRTSDT`, the baseline record;
  blank otherwise.
- `BASE`: the baseline record's result, on every record of the
  subject and parameter, the visits before it included; blank when
  the subject has no collected result for the parameter on or before
  the first dose, even when a later visit has one.

**Note:** the baseline is the first non-missing result before
treatment starts. A result dated on the first-dose day counts as
before treatment, since the dates carry no time; a result after the
first dose is never the baseline. Each subject-parameter pair has only
its own baseline.
