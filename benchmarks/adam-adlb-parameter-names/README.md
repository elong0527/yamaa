# Name Each Laboratory Parameter and Assign Its Analysis Visit

**Goal:** derive the parameter name (`PARAM`) of each laboratory result, and
its analysis visit (`AVISITN`, `AVISIT`), named from the study's terminology.

**Input:** SDTM laboratory results (`LB`) with the study and subject
identifiers, the sequence number, the test code, the numeric result, the
collected visit (`VISITNUM`, `VISIT`) and the study day (`LBDY`). An
unscheduled visit has a decimal visit number after the visit before it, such
as `1.01` after visit `1`.

**Variables:**

- `PARAMCD` is the parameter code, the collected test code.
- `PARAM` is the name the study's parameter terminology gives the code,
  such as `Alanine Aminotransferase (U/L)` for `ALT`.
- `VISITNUM` and `VISIT` are the collected visit.
- `ADY` is the study day of the result, carried from `LBDY`.
- `AVISITN` is the analysis visit number. A result from a scheduled visit
  is analysed at that visit, whatever its study day. A result from an
  unscheduled visit takes the analysis visit whose window holds its study
  day: `1` on day 1 or earlier, `2` on days 2 through 21. An unscheduled
  result outside every window, or without a study day, takes `99`.
- `AVISIT` is the name the study's visit terminology gives the analysis
  visit number, such as `Week 2` for `2`; a number the terminology does not
  list, `99`, is `Unscheduled`.
- `AVAL` is the numeric result.

**Note:** each name is stated once, beside its code in the study's
terminology, and every dataset that names a parameter or a visit reads it
from there, so no dataset can spell a name differently. The windows only
place unscheduled results: a scheduled visit held early or late keeps its
own visit. Every result keeps its record, so an analysis visit can hold a
scheduled and an unscheduled result; choosing the one a by-visit summary
uses is a separate step.
