# Conditional Compartments

**Goal:** build one record per skin compartment a subject has for
the test code (`IL13`), carrying `LBTESTCD`, `LBTEST`, `LBSPEC`,
`LBLOC`, `LBORRES`, `LBORRESU`, `LBSTRESC`, `LBSTRESN`, `LBSTRESU`,
and `LBSTAT`.

**Input:** one row per subject carrying cohort, and for each
compartment the result and a box the site marks when that
compartment's sample was not done, plus the unit.

**Variables:**

- `LBSEQ` numbers a subject's records, the lesional record before
  the non-lesional one; the records are listed by subject, then
  `LBSEQ`.
- `LBTESTCD` is `IL13` on every record.
- `LBTEST` is `Interleukin 13` on every record.
- `LBSPEC` is `SKIN` on every record.
- `LBLOC` is `LESIONAL` on the lesional record and `NON-LESIONAL`
  on the non-lesional record; the lesional record is built only
  when a cohort is recorded and is not `NONAD`, while every subject
  gets the non-lesional record.
- `LBORRES` is the collected result as reported, taken from the
  lesional result on lesional records and from the non-lesional
  result on non-lesional records; blank when the sample was not
  done.
- `LBORRESU` is the collected unit, taken on every record,
  including records whose result is blank.
- `LBSTRESC` is the result in standard format; the collected unit
  is already the standard unit, so it is the result as reported,
  and blank when the sample was not done.
- `LBSTRESN` is the numeric form of the reported result; missing
  when the reported result is blank. A result that is not a number
  stops the run.
- `LBSTRESU` is the standard unit, the same as `LBORRESU`, on every
  record.
- `LBSTAT` is `NOT DONE` when the site marked that compartment's
  sample not done; blank otherwise.

**Note:** only the site's not-done mark makes a record `NOT DONE`.
A blank result the site did not mark is missing data that needs a
query to the site, so it stops the run rather than being reported
as not done. A missing lesional record means the subject has no
lesional compartment, which a `NONAD` cohort shows without any
mark.
