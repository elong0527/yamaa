# Collected Daily Dosing

**Goal:** build one EC (Exposure as Collected) record per dosing-log
day, carrying `ECSEQ`, `ECTRT`, `ECMOOD`, `ECOCCUR`, `ECREASND`, `ECDOSE`,
`ECDOSU`, `ECDOSFRM`, `ECDOSFRQ`, `ECROUTE`, `ECSTDTC`, `ECENDTC`, and
`ECADJ`.

**Input:** a daily dosing log, one row per subject per day, carrying
the date, tablets taken, whether the dose was taken, the reason a dose
was missed, and the reason a dose was adjusted.

**Variables:**

- `ECSEQ` numbers the subject's dosing days in date order. With
  `STUDYID` and `USUBJID` it identifies the record.
- `ECMOOD` is `PERFORMED` on every record: these are administrations
  as collected.
- `ECOCCUR` is `Y` when the subject took the day's dose, `N` when the
  dose was not taken.
- `ECREASND` is the reason the dose was not taken, for example
  `SUBJECT FORGOT DOSE`; blank when the dose was taken.
- `ECDOSE` is the tablets taken that day; blank on a day the dose was
  not taken.
- `ECSTDTC` and `ECENDTC` are the dosing day, since one record covers
  one day.
- `ECADJ` is the reason the log records for adjusting that day's dose,
  for example `ADVERSE EVENT`; blank when the dose was not adjusted.

**Note:** a dose reduced because of an adverse event carries the reason
(`ADVERSE EVENT`), while the reduction itself shows in `ECDOSE`. A
missed day keeps the treatment's unit, form, frequency, and route with
no dose and the missed reason.
