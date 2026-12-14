# Combination Regimen

**Goal:** carry each administered combination component with its
dose, unit, administration interval, and adjustment reason, adding
`EXSEQ`, `EXTRT`, `EXDOSE`, `EXDOSU`, `EXSTDTC`, `EXENDTC`, and
`EXADJ`.

**Input:** collected exposure records with one row per administered
component, carrying treatment, dose, unit, administration interval,
and adjustment reason.

**Variables:**

- `EXSEQ` is the order of the administration within the subject,
  numbered by start date and then, on the same date, by treatment
  name.
- `EXDOSU` is the unit of the administered dose as collected;
  milligrams (`mg`) and milligrams per square metre (`mg/m2`) remain
  distinct. A dose targeted at an area under the curve, as for
  carboplatin, is the milligrams given, not the target.
- `EXADJ` is the reason collected for adjusting the dose (for example
  `ADVERSE EVENT`); blank when none was reported.

**Note:** a saline placebo component is administered, so it keeps its
`EXDOSE` of `0`; a zero dose is not an uncollected dose.
