# Split Adverse Events at Severity Changes

**Goal:** split each adverse event (AE) into continuous analysis periods
and mark treatment-emergent periods (`TRTEMFL`).

**Input:** AE holds one record per event, with its sequence (`AESEQ`),
sponsor identifier (`AESPID`), term (`AEDECOD`), overall start/end
(`AESTDTC`, `AEENDTC`) and maximum on the one scale the event was
assessed on: severity (`AESEV`) or toxicity grade (`AETOXGR`). Findings
About (FA) holds that scale's findings, severity (`SEV`) or toxicity
grade (`TOXGR`), at onset and each collected change time (`FADTC`);
`FASPID` matches the event's `AESPID`. The subject-level analysis
dataset (ADSL) supplies first exposure (`TRTSDTM`), empty for an
untreated subject.

**Variables:**

- `ASEQ` numbers analysis periods within a subject; repeated `AESEQ`
  retains the source event identity and its original values.
- `ASTDTM` starts a period at a collected change time. `AENDTM` is the
  next period's start, or the original end for the last period; an
  ongoing event's last end stays empty.
- `ASEV` and `ATOXGRN` hold the period's severity and numeric toxicity
  grade (1 through 5). Each persists until that dimension changes;
  without an earlier collected value it stays empty, so the scale an
  event was not assessed on stays empty throughout.
- `TRTEMFL` is `Y` for events starting at or after first exposure. For
  an ongoing pre-treatment event, it starts at the first post-exposure
  increase over the last pre-treatment severity or grade and remains
  `Y` on subsequent periods. Earlier periods, improvement alone and
  untreated subjects' periods stay empty.

**Note:** findings are collected effective change times, rather than
visit assessments from which a change time must be inferred. Findings
collected at one time create one period. Missing comparison values show
no worsening for that dimension, so only the scale an event was assessed
on can make it emergent. Separate events sharing a term remain separate.
Periods are continuous with end equal to next start.
