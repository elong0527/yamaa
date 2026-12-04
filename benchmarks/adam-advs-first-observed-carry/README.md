# Baseline from the First Observed Vital-Sign Result

**Goal:** flag each subject's first observed result for a vital-sign
parameter as the baseline record (`ABLFL`), and give its value as the
baseline (`BASE`) on every record of the subject and parameter.

**Input:** vital-sign records keyed by subject, parameter code, and
visit number, each carrying the collected numeric result. A visit
with no collected result still has a record.

**Variables:**

- `PARAM`: the parameter label with its unit, such as `Systolic Blood
  Pressure (mmHg)` for `SYSBP`.
- `AVISITN`: the visit number of the measurement.
- `AVAL`: the collected numeric result, blank when the visit has
  no collected result.
- `ABLFL`: `Y` on the subject's first visit with a collected result
  for the parameter, the baseline record; blank otherwise.
- `BASE`: the baseline record's result, on every record of the
  subject and parameter, the visits before it included; blank when
  the subject has no collected result for the parameter.

**Note:** the baseline is defined as the first non-missing result, and
it never crosses subjects or parameters: each subject-parameter pair
has only its own baseline.
