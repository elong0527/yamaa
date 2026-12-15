# Apply the stated policy to qualified laboratory results

**Goal:** keep the collected result in `LBSTRESC`, produce numeric `AVAL`,
and identify substituted results with `DTYPE`.

**Input:** Study Data Tabulation Model (SDTM) laboratory results for human
immunodeficiency virus ribonucleic acid (HIV RNA), reported as text in
copies/mL, including inequalities and missing results.

**Variables:**

- `PARAMCD` identifies the laboratory test, carried from `LBTESTCD`.
- `LBSTRESC` keeps the collected result text as SDTM reported it; blank
  when no result was reported.
- `AVAL` follows the study's one-unit policy: subtract 1 from a strict
  `<` limit and add 1 to a strict `>` limit. Inclusive `<=` and `>=` limits
  use the boundary itself. An ordinary number or `=` result retains its
  numeric value; a missing result stays missing, distinct from zero.
- `AVALU` carries the standard unit, copies/mL.
- `DTYPE` is `IMPUTATION` for an inequality result; blank otherwise.

**Note:** the one-unit offset is an authored study convention. It does not
claim to recover the unmeasured result. Only nonnegative decimal numbers,
optionally preceded by `<`, `>`, `<=`, `>=`, or `=`, are accepted; other
reported text stops the run. The collected text stays in `LBSTRESC` and
`AVALC` is left out: `<=50` and `=50` both give `AVAL` 50, and when both are
populated the Analysis Data Model (ADaM) asks for a one-to-one relationship
between `AVAL` and `AVALC` within a parameter.
