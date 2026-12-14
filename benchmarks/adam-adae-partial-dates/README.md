# Partial Date Imputation

**Goal:** one row per adverse event (AE) with an analysis start date
(`ASTDT`) completed from the collected start at whatever precision
it was collected, a flag (`ASTDTF`) marking the dates whose day was
supplied, and a treatment emergence flag (`TRTEMFL`).

**Input:** adverse event records carrying the reported term
(`AETERM`) and the collected start (`AESTDTC`, ISO 8601): a full
date, a year and month, a year alone, or nothing at all, plus the
first-exposure date (`TRTSDT`) from the subject-level analysis
dataset (ADSL), empty when the subject has no ADSL record.

**Variables:**

- `ASTDT` is the analysis start date. A fully collected date is used
  as it stands. A year and month is completed to the 15th. A year
  alone and a missing value give no analysis date.
- `ASTDTC` is the same analysis date written as text, empty when
  there is no analysis date.
- `ASTDTF` is `D` when the day was supplied to complete the date. It
  is empty when the date was collected in full and when no analysis
  date could be formed, so the flag always matches the date shown.
  In CDISC terms only the day was imputed, which is the level of
  imputation the flag records.
- `TRTEMFL` is `Y` unless the collected start shows the event began
  before first exposure. Treatment in this study continues to the end
  of the study, so its treatment-emergent period opens at first
  exposure and has no end after last exposure; only the start, which
  a partial date can leave in doubt, decides the flag. It is `Y` when
  the analysis start falls on or after `TRTSDT`, and, when there is
  no analysis date, whenever the collected start cannot be ruled
  pre-treatment. A missing start shows nothing about the onset, and
  a year alone shows it only when the whole year ends before
  `TRTSDT`, so a year containing first exposure is flagged and an
  earlier year is not. This is the conservative convention
  `adam-adae-onset-emergence` also follows, where the period also
  closes a set number of days after last exposure. `TRTEMFL` stays
  empty when the event started before first exposure and when the
  subject's first-exposure date is unknown. A supplied day counts
  exactly as a collected one would, so `ASTDTF` tells a reader which
  flagged events rested on a supplied day, and an empty `ASTDT` beside
  `Y` marks an event flagged because its onset could not rule it out.

**Note:** a supplied day is never placed before a first exposure
that falls inside the collected month. When the 15th would fall
before `TRTSDT`, the date moves forward to the exposure date, which
the collected month still allows. When the whole collected month
ends before the exposure date, no day it allows could reach it, so
the date stays on the 15th rather than moving into a month nobody
recorded, and the event is not treatment emergent. A fully collected
date is left exactly as collected even when it falls before
`TRTSDT`, because there is nothing about it to choose.
