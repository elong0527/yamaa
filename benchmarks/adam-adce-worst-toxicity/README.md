# Worst Severity per Subject

**Goal:** flag each subject's first clinical event (CE) of maximum
severity, adding `ASTDT`, `ASEV`, `ASEVN` and `AOCCIFL`.

**Input:** SDTM clinical event records carrying sequence number
(`CESEQ`), reported term (`CETERM`), collected severity (`CESEV`),
and start date (`CESTDTC`, a complete date).

**Variables:**

- `ASTDT`: analysis start date, the date the event started
  (`CESTDTC`).
- `ASEV`: analysis severity, carrying the collected severity
  (`CESEV`); blank when none was collected.
- `ASEVN`: numeric rank of `ASEV`, `1` for MILD through `3` for
  SEVERE; blank when no severity was collected.
- `AOCCIFL`: the first occurrence of the maximum severity within the
  subject: `Y` on the event with the greatest `ASEVN` for the
  subject; blank otherwise. Ties break by earliest `ASTDT`, then
  lowest `CESEQ`, so at most one event per subject is flagged.

**Note:** an event without a severity can never be flagged, so a
subject with no severity collected has no flagged event. The flag
ranks the collected severity alone: severity is not a toxicity grade,
and no grade is collected or inferred from it.
