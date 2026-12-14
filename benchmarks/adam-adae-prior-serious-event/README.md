# Name Each Event's Prior Serious Event

**Goal:** for each non-serious adverse event, name the subject's
most recent serious event that started before it (`PRIOR_SAEFL`,
`PRIOR_SAEDECOD`, `PRIOR_SAESEQ`) and the subject's first serious
event (`FIRST_SAEDECOD`, `FIRST_SAESEQ`), and for every event the
subject's event that started just before it (`PREV_AEDECOD`).

**Input:** adverse event records with study, subject, and sequence
(`STUDYID`, `USUBJID`, `AESEQ`), the dictionary term (`AEDECOD`),
whether the event was serious (`AESER`), and the start date
(`AESTDTC`).

**Variables:**

- `ASTDT`: the start date, which orders the subject's events. Events
  that start on the same day are ordered by sequence number, which
  otherwise says nothing about when an event happened.
- `PRIOR_SAEFL`: `Y` on a non-serious event that started after one
  of the subject's serious events, empty otherwise.
- `PRIOR_SAEDECOD` / `PRIOR_SAESEQ`: the term and sequence number of
  the most recent serious event that started before it, empty when
  there is none. A serious event that started later is never prior,
  however small its sequence number.
- `FIRST_SAEDECOD` / `FIRST_SAESEQ`: the term and sequence number of
  the subject's first serious event, named on each non-serious event,
  including one that started before it; empty when the subject had no
  serious event.
- `PREV_AEDECOD`: the term of the subject's event that started just
  before this one, serious or not; empty on the subject's first
  event.

**Note:** the prior and first serious event fields support medical
review of the non-serious events that follow a serious one, which a
reviewer reads as possible complications or after-effects of it, so
only non-serious events carry them. A serious event's own record
leaves them empty: it is reviewed on its own, in the serious adverse
event listings and narratives. The serious events are listed first
and the non-serious ones after them, each in collection order; the
preceding event is named on every record and may be of either kind.
