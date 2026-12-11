# Death Carryforward

**Goal:** build one Analysis Data Model (ADaM) adverse events row per
collected adverse event (AE), carrying the coded term (`AEDECOD`) and
start date (`ASTDT`) through and adding `DTHFL`, `DTHCAUS`, and `DTHDT`
for the subject's death.

**Input:** SDTM adverse events with coded term (`AEDECOD`), outcome
(`AEOUT`), start date (`AESTDTC`) and end date (`AEENDTC`), plus SDTM
demographics with the date of death (`DTHDTC`).

**Variables:**

- `ASTDT` is the event's start date, `AESTDTC`.
- `DTHFL` is `Y` on every event of a subject with a fatal event or a
  death date recorded in demographics; empty otherwise.
- `DTHCAUS` names the fatal event, using the coded term of the
  subject's event whose outcome is death; empty when no event was
  reported fatal.
- `DTHDT` is the date the subject died: the death date recorded in
  demographics, or, when demographics has none, the end date of the
  fatal event, since a fatal event ends on the date of death; empty
  when neither exists.

**Note:** when a subject has more than one fatal event, the latest by
start date supplies the cause, and a tie on start date goes to the
highest `AESEQ`. The event closest to death is taken as its cause, a
sponsor rule that the statistical analysis plan states; another study
may name the primary cause of death in its own data. A fatal event can
start days before death, so its start date is never the date of death. A
death recorded only in demographics gives a date but no cause, because
there is no event term to name.
