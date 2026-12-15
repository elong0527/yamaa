# Disposition Sequence

**Goal:** build one output record per collected disposition
record, carrying `DSDECOD`, `DSCAT` and `DSDTC`, with `DSSEQ`
numbering each subject's records from the earliest collection
date, and the records listed by subject and `DSSEQ`.

**Input:** one row per collected form, with the subject in the
subject field, the recorded outcome in the outcome field, and the
collection date text in the date field. The form label does not
feed any output column.

**Variables:**

- `DSSEQ` numbers the subject's records in the time order of
  their collection dates, earliest first, whatever order the forms
  were entered in. A date collected as a year and month alone takes
  its place by that month. A record with no date is numbered after
  dated records.
- `DSDECOD` copies the recorded outcome: `INFORMED CONSENT
  OBTAINED`, `RANDOMIZED`, `COMPLETED`, `ADVERSE EVENT` or
  `SCREEN FAILURE`.
- `DSCAT` is `PROTOCOL MILESTONE` when the outcome is `INFORMED
  CONSENT OBTAINED` or `RANDOMIZED`, and `DISPOSITION EVENT` for
  any other outcome.
- `DSDTC` is the collection date in ISO 8601 exactly as collected:
  a date collected as a year and month alone stays partial, never
  completed to a day. It is empty when no date was collected.

**Note:** a subject who failed screening and was screened again
keeps every record of both screenings: the first consent, the
screen failure, the new consent and the randomization, numbered
in that order by their dates.
