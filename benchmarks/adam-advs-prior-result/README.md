# Retain the Latest Earlier Character Result

**Goal:** build one ADVS row per collected character-result row,
carrying `PARAMCD`, `AVISITN`, and `AVALC` through unchanged and
adding `PRVAVALC` for the closest earlier non-blank result.

**Input:** collected blood pressure interpretations for three
subjects, with parameter code, visit number, and character result
(`NORMAL`, `ABNORMAL, NOT CS` or `ABNORMAL, CS`, where CS means
clinically significant).

**Variables:**

- `PARAM` is the parameter label, such as `Systolic Blood Pressure
  Interpretation` for `SYSBPINT`.
- `AVISITN` is the visit number that orders rows within a parameter.
- `AVALC` is the current character result, kept as collected; blank
  when no result was collected.
- `PRVAVALC` is a sponsor-defined variable: the closest earlier
  non-blank result for the same subject and parameter, never the
  row's own; blank when no earlier row of the parameter has a result.

**Note:** within a parameter, rows are ordered by visit number with
missing numbers last, and rows sharing a visit number (or both
missing one) keep their collected order. The look-back skips blank
results, so it can cross consecutive blank rows, but it never
crosses into another parameter. A subject with a single collected
row, and a parameter whose earlier rows are all blank, both leave
`PRVAVALC` blank.
