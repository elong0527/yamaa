# Time to Deterioration for a PRO Endpoint

**Goal:** build one time-to-deterioration record per subject from
visit-level patient-reported outcome (PRO) scores, with parameter code
`TTDGHS` (`Time to Deterioration in Global Health Status (months)`, naming
the unit of `AVAL`), carrying `STARTDT`, `ADT`, `AVAL`, `CNSR`, `EVNTDESC`,
`CNSDTDSC`, `SRCDOM`, `SRCVAR`, and `SRCSEQ`.

**Input:** subject-level randomization and death dates (`RANDDT`,
`DTHDT`), visit-level PRO scores on a 0 to 100 scale, each with a
sequence number (`QSSEQ`), an assessment date (`ADT`), and a score
(`AVAL`), and disposition records (`DSDECOD`, `DSDTC`). Disease
progression, study discontinuation, and withdrawal of consent are the
censoring reasons; any other disposition, such as study completion, is
not one.

**Variables:**

- `STARTDT` is the randomization date, the origin from which the time
  to deterioration is counted.
- `ADT` is the analysis date. A deterioration is an assessment dated after
  the subject's earliest scored (baseline) assessment whose score is at
  least 10 points below the baseline score, and the deterioration date is
  the date of the earliest one. `ADT` is the deterioration date when it is
  dated after neither the death nor the first censoring reason, so a
  deterioration and a death on the same date count as deterioration; else
  the death date when the subject died and the death is not dated after
  the first censoring reason. With neither, `ADT` is the last scored
  assessment dated on or before the first censoring reason, or the last
  scored assessment when the subject has no censoring reason, or
  randomization when no assessment qualifies.
- `AVAL` is the number of whole calendar months from `STARTDT` to
  `ADT`.
- `CNSR` is `0` when the subject has a deterioration or death event
  and `1` otherwise.
- `EVNTDESC` is `PRO DETERIORATION` for a deterioration event, `DEATH`
  for a death event, and `CENSORED` otherwise.
- `CNSDTDSC` is blank for an event, holds the censoring reason
  (`DISEASE PROGRESSION`, `STUDY DISCONTINUATION`, or `WITHDRAWAL OF
  CONSENT`) when one is available, and is `STUDY COMPLETION` otherwise.
- `SRCDOM` is `QS` for a deterioration or a censored record with a
  supporting assessment, and `ADSL` for a death or a record censored at
  randomization.
- `SRCVAR` is `ADT` for a deterioration or a censored record with a
  supporting assessment, `DTHDT` for a death, and `RANDDT` for a record
  censored at randomization.
- `SRCSEQ` is the sequence number from the deterioration or censoring
  assessment, and blank when the analysis date comes from a
  subject-level date.

**Note:** progression, discontinuation, and withdrawal are censoring
reasons, never events: a subject who progresses before any
deterioration is censored at the last assessment on or before the
progression date, and a deterioration dated the same day as the
progression still counts as the event.
