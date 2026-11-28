# Reference Range Flags

**Goal:** carry each collected test result with its standard unit,
attach the reference limits for its test and the subject's sex, and
flag the result against them: `LBSTNRLO`, `LBSTNRHI`, and
`LBNRIND`.

**Input:** collected results, one row per result carrying the test
code and name, the numeric result and its standard unit; a
demographics input carrying sex by subject; plus a reference
dictionary keyed by test code and sex giving the unit of the limits
and the lower and upper limits.

**Variables:**

- `LBTESTCD` is the test code as collected, in CDISC controlled
  terminology; together with sex from DM it selects the reference
  entry.
- `LBTEST` is the test name as collected.
- `LBSTRESN` is the numeric result in standard units as collected;
  missing when the result was not collected.
- `LBSTRESU` is the result's standard unit as collected, whether or
  not the test has a reference entry; missing when the source unit
  is missing.
- `LBSTNRLO` is the lower reference limit in standard units.
- `LBSTNRHI` is the upper reference limit in standard units.
- `LBNRIND` is `LOW` when the result is below the lower limit,
  `HIGH` when it is above the upper limit, and `NORMAL` otherwise;
  blank when the result or either reference limit is missing.

**Note:** a test-and-sex combination with two reference entries
stops the run, and so does a result whose unit is not the unit of
its reference entry. A combination with no entry leaves both limits
blank, and its range indicator stays blank, while the result keeps
its unit. A record whose result is missing keeps its collected unit,
when present, and its reference limits.
