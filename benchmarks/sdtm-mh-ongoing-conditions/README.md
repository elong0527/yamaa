# Ongoing Conditions with Partial Dates

**Goal:** build the medical history (MH) records from the history form,
keeping each condition's start at the precision it was recorded and showing
whether it ended before, or was still going at, the screening visit.

**Input:** one record per condition reported on the form, each numbered by
its record sequence (`MHSEQ`), with the collected start year and month,
the collected end date, the answer to "Is the condition ongoing?" (`Y`,
`N`, or blank when not answered), and the screening visit date recorded
on the same form.

**Variables:**

- `MHTERM` is the condition as written on the form.
- `MHSTDTC` is the start of the condition at the precision recorded: the
  year alone (for example `2015`) when only the year was known, or year and
  month (for example `2019-03`); empty when no year was recorded.
- `MHENDTC` is the date the condition ended, when an end was recorded.
- `MHENRTPT` says how the condition's end relates to the screening visit:
  `ONGOING` when the answer said it was still active. Otherwise a recorded
  end date gives `BEFORE` when it comes before the screening visit date,
  `COINCIDENT` when it is the same day, and `AFTER` when it comes later
  (the form was updated after screening). With no end date, an answer of
  `N` gives `BEFORE`, not `ONGOING`: the site recorded that the condition
  was no longer active at screening, so it had ended before the visit
  even though its end date is unknown. An unanswered question with no end
  date leaves it empty.
- `MHENTPT` names the visit the end reference is measured against,
  `SCREENING`; empty when there is no end reference.

**Note:** a condition still active at the screening visit carries no end
date: the ongoing answer is the record of its end status, and the
screening visit is named as the reference for every end reference.
