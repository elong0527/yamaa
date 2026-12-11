# Turn protocol metadata into trial summary parameters

**Goal:** create a trial summary (TS) record for each protocol parameter,
with its value (`TSVAL`), controlled term code (`TSVALCD`) and reference
terminology (`TSVCDREF`).

**Input:** a trial metadata export, with a study identifier, trial title,
phase, randomization decision, planned enrollment, blinding, sponsor name
and its Data Universal Numbering System (DUNS) number, and the study start
and end dates.

**Variables:**

- `TSSEQ` orders the parameters: title, phase, randomization, planned
  enrollment, blinding, sponsor, study start date, then study end date.
- `TSPARMCD` and `TSPARM` identify and name each parameter.
- `TSVAL` holds the protocol title, the standard phase term, `Y` for a
  randomized trial or `N` otherwise, the planned enrollment as text, the
  standard blinding term (`DOUBLE BLIND`), the sponsor's name, or a study
  date in ISO 8601 form.
- `TSVALCD` holds the NCI concept code for phase, randomization and
  blinding, and the sponsor's DUNS number; it is empty for the title, the
  planned enrollment and the dates.
- `TSVCDREF` is `CDISC` for the controlled terms, `DUNS` for the sponsor,
  `ISO 8601` for the dates, and empty for the title and planned
  enrollment.

**Note:** a missing protocol parameter stops the run. Each value fits in
one trial summary record.
