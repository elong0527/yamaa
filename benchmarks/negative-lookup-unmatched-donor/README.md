# Reject a Death Record That Matches No Subject

**Goal:** add the date of death (`DTHDTC`) to one record per enrolled
subject, using every collected death.

**Input:** enrolled subjects with their sex, and a separate table of deaths
with the date of each.

**Variables:**

- `DOMAIN` would be `DM` on every record.
- `SEX` would be the subject's recorded sex.
- `DTHDTC` would be the subject's date of death, and empty for a subject
  with no death record.

**Note:** a subject without a death record is expected, but a death record
whose subject is not enrolled is not: it usually means a mistyped identifier
or an extract of another study, and leaving it out would lose a death without
a trace. Such a record rejects the run and is named, and no dataset is
accepted.

## How to fix

Find out which subject died. Correct the identifier of the death record
`YAMAA-01-130` in its source, or add the subject when the enrollment extract
is the incomplete one, then rerun.

When the table is known to hold deaths of people who are not in this study,
such as those who failed screening, name them in the source or select the
study's own records, and keep the check:

```yaml
rows:
  - id: unmatched_deaths
    dataset: DEATH
    filter: "SUBJ_USUBJID IS NULL AND DEATH.SCRNFAIL = 'N'"
```

Do not remove the check to make the run pass: the output would then hold a
subject who is not enrolled. Without the rows of `unmatched_deaths` as well,
the run succeeds and the death is in no output.
