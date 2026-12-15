# Keep Only Serious Events

**Goal:** the serious adverse event (SAE) subset of the Analysis
Dataset for Adverse Events (ADAE): one row per serious adverse event
(AE), carrying `AEDECOD` and `AESER`, for the SAE listings and tables
to read.

**Input:** collected adverse events with study, subject, and
sequence (`STUDYID`, `USUBJID`, `AESEQ`), the dictionary term
(`AEDECOD`), and whether the event was serious (`AESER`).

**Variables:**

- `AEDECOD` is the dictionary term collected for the event.
- `AESER` is `Y` on every row, because only serious events are
  kept.

**Note:** the output is an intermediate reporting dataset, not the
submitted ADAE. The submitted ADAE keeps every adverse event,
serious or not, and `AESER` marks the serious ones; this subset is
what an SAE listing or table selects from it. Rows follow the order
in which the events were collected, so the serious events of one
subject stay interleaved with the serious events of other subjects
exactly as collected. A non-serious event -- or one whose
seriousness was never recorded (blank `AESER`) -- leaves no row.
