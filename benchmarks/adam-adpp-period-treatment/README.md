# Link each PK parameter to its period, treatment and dose

**Goal:** give every pharmacokinetic (PK) parameter record of a two-period
crossover the analysis period (`APERIOD`) and actual treatment (`TRTA`) of
the period that holds its reference dose time, and the actual dose
(`DOSEA`, unit `DOSEU`) given at that time.

**Input:** PK parameters (PP), one record per subject, analyte (`PPCAT`),
parameter and profile, with the date and time of the profile's reference
dose (`PPRFTDTC`); the subject-level analysis dataset (ADSL), one record
per subject, with each period's start and end date and time and the
treatment actually given in it (`TRT01A`, `TRT02A`); and exposure (EX), one
record per dose with its start date and time, dose and unit.

**Variables:**

- `PARCAT1`, `PARAMCD`, `PARAM` and `PPRFTDTC` carry the analyte, the
  parameter and the reference date and time from PP.
- `APERIOD` is the subject's period whose start and end, both included,
  hold the reference date and time; empty when no period holds it.
- `TRTA` is the actual treatment of that period from ADSL; empty with
  `APERIOD`.
- `DOSEA` and `DOSEU` are the dose and unit of the subject's dose that
  starts exactly at the reference date and time; empty when none does.
- `AVAL` and `AVALU` are the parameter's standard result and unit.

**Note:** the period and treatment come from ADSL alone and the dose from
EX alone, so a reference time inside a period at which no dose starts keeps
its period and treatment with no dose, while a time between periods, as in
a washout, has none of the four. A dose earlier or later on the same day is
not the parameter's dose. A subject missing from ADSL, or two doses of one
subject with one start, stops the run.
