# Flag QTcF Values and Increases Beyond Categorical Limits

**Goal:** derive the criteria `CRIT1` to `CRIT5` and their flags: whether an
on-treatment Fridericia-corrected QT interval (QTcF) lies above 450, 480 or
500 milliseconds (ms), and whether its increase from baseline lies above 30
or 60 ms.

**Input:** electrocardiogram (ECG) analysis records, one per subject,
parameter and analysis visit, with the value `AVAL` in ms, the baseline flag
`ABLFL`, the on-treatment flag `ONTRTFL`, and the baseline value `BASE` and
change from baseline `CHG` already in place.

**Variables:**

- `CRIT1`: `QTcF > 450 ms`; empty when the record is not assessed or
  `AVAL` is missing.
- `CRIT1FL`: `Y` when `AVAL` is above 450 ms and `N` otherwise.
- `CRIT2`: `QTcF > 480 ms`; empty when the record is not assessed or
  `AVAL` is missing.
- `CRIT2FL`: `Y` when `AVAL` is above 480 ms and `N` otherwise.
- `CRIT3`: `QTcF > 500 ms`; empty when the record is not assessed or
  `AVAL` is missing.
- `CRIT3FL`: `Y` when `AVAL` is above 500 ms and `N` otherwise.
- `CRIT4`: `QTcF increase from baseline > 30 ms`; empty when the record is
  not assessed or has no `CHG`, as without a baseline value.
- `CRIT4FL`: `Y` when `CHG` is above 30 ms and `N` otherwise; a decrease
  never meets it, however large.
- `CRIT5`: `QTcF increase from baseline > 60 ms`; empty when the record is
  not assessed or has no `CHG`, as without a baseline value.
- `CRIT5FL`: `Y` when `CHG` is above 60 ms and `N` otherwise; a decrease
  never meets it, however large.

**Note:** only on-treatment QTcF records (`ONTRTFL` is `Y`) are assessed;
baseline records, records after the on-treatment window and other
parameters, such as the uncorrected QT interval, carry no criterion. A
record with no `CHG` still has its absolute criteria, `CRIT1` to `CRIT3`,
assessed. Values are compared unrounded, and a value exactly at a limit,
such as an increase of exactly 30 ms, reads `N`. Each flag is empty
exactly where its criterion is. A baseline record marked on treatment, or
a change without a baseline value, stops the run.
