# Name Every Defect Seeded in the Source Data

**Goal:** measure how much a specification checks, by running it over adverse
events that hold one known defect of each common kind.

**Input:** one `spec.yaml` over adverse events with their collected severity,
dates, study day and sequence number, and the demographics with each
subject's reference start date.

**Checks:** each seeded defect is named by exactly one check.

- `end-not-before-start`: an event that ends before it starts
  (`YAMAA-01-101`, `E02`).
- `one-event-per-sequence-number`: two events of one subject with the same
  `AESEQ` (`YAMAA-01-102`, `E01` and `E02`).
- `allowed_values` on `AESEV`: a severity outside the permitted list
  (`YAMAA-01-102`, `E03`).
- `study-day-agrees`: a collected study day that the event's own date
  contradicts (`YAMAA-01-102`, `E04`).
- `event-has-a-subject`: a subject the demographics do not hold
  (`YAMAA-01-109`, `E01`).

**Variables:**

- `AESPID`: the identifier of the event on the collection form.
- `AESEQ`, `AESEV`: the sequence number and the severity as collected.
- `ASTDT`, `AENDT`: the event's start and end dates as collected.
- `ASTDY`: the study day the event started, counted from the reference start
  date with no day zero; empty when either date is missing.
- `ADURN`: the event's length in days, counting both its first and last day;
  negative when the event ends before it starts.

The run report (`adae-checks.csv`) has one row per item, named by its kind
(`KIND`). Every row names the dataset (`ARTIFACT`), its place in the spec
(`SPEC_PATH`) and its subject (`NAME`). A check row carries its label (`ID`),
the column it covers (`TARGET`), the rule it applies (`RULE`), its
`SEVERITY`, whether it held (`OUTCOME`), the failure (`CONDITION`), how many
units failed out of how many it examined (`COUNT`, `TOTAL`), the events that
failed (`KEYS`) and the remaining facts (`DETAILS`).

**Note:** none of these checks runs unless the specification states it:
without them the same run succeeds in silence and publishes a negative
duration. The five above are warnings here, so one run lists every defect; as
an error, the default, the first one stops the run. A missing date breaks no
check, and `not_missing` on `AESEQ`, an error, shows a check that held.
