# On-Treatment Flags

**Goal:** flag each concomitant medication taken while the subject is on
treatment, adding `ONTRTFL`.

**Input:** the subject's medication records (`input/cm.csv`) with the
collected start and end dates and, for a medication whose end date was not
collected, where the site placed its end relative to the study's reference
period (`CMENRF`), plus the subject-level records (`input/adsl.csv`)
carrying each subject's first and last treatment dates. A subject whose
subject-level record carries empty treatment dates keeps both treatment
dates empty.

**Variables:**

- `STUDYID`, `USUBJID`, `CMSEQ` are carried through as collected.
- `CMTRT` is the reported medication name, carried through as collected.
- `ASTDT` and `AENDT` are the medication's analysis start and end dates.
- `CMENRF` is the collected end relative to the study's reference period,
  which starts on the first treatment date: `BEFORE` when a medication
  without an end date stopped before that period; empty when the end date
  was collected or the site recorded nothing.
- `TRTSDT` and `TRTEDT` are the subject's first and last treatment dates.
- `ONTRTFL` is `Y` when the medication dates overlap the treatment period;
  blank otherwise. A medication ending before treatment starts, or starting
  after treatment ends, is left unflagged.

**Note:** a missing date is read from the other collected information
before overlap is assumed. A medication with a missing end date that the
site recorded as ending before the reference period (`CMENRF` is `BEFORE`)
ended before treatment and is left unflagged; one with a missing start
date that ends before treatment starts is left unflagged too. Only when
neither the known dates nor `CMENRF` rule overlap out is a medication with
a missing date assumed to overlap, the conservative reading. A missing
treatment end date leaves the period open-ended, while a subject with no
treatment start date is never flagged.
