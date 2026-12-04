# Carry the last observed value across missing visits

**Goal:** add a last observation carried forward (LOCF) record for each
missing vital signs result, holding the last value observed before it in
`AVAL`, beside the collected record.

**Input:** one planned vital signs assessment per subject, parameter,
and analysis visit, holding either a collected value or a gap.

**Variables:**

- `ASEQ` numbers each subject's records by parameter and visit, the
  collected record before the LOCF record of the same visit.
- `PARAM` is the parameter label with its unit, such as `Systolic
  Blood Pressure (mmHg)` for `SYSBP`.
- `AVISITN` identifies the planned analysis visit.
- `AVAL` is the collected value on a collected record, missing when
  nothing was collected. On an LOCF record it is the value from the
  closest earlier visit, in visit-number order, that has one, for the
  same subject and parameter; zero is a collected value that is carried
  like any other.
- `DTYPE` is `LOCF` on the added record and blank on a collected
  record, so a carried value is never mistaken for an observed one.

**Note:** every collected record is kept, so the collected and the
carried value of a visit can be told apart. A gap before the first
collected value gets no LOCF record, since there is nothing to carry.
