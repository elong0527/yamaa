# Read One Cutoff Date in the Filter and in the Values

**Goal:** report adverse events as they were known on the data cutoff date,
with the date written in one place.

**Input:** one `spec.yaml` over adverse event records, each with the date the
event ended and the date the record was entered in the database.

**Variables:**

- `DOMAIN`: `AE` on every record.
- `AETERM`: the event as reported.
- `AEENDTC`: the date the event ended; empty when it had not ended by the
  cutoff date, even if a later end date was collected since.
- `AEOUT`: `RECOVERED/RESOLVED` when the event had ended by the cutoff date,
  else `NOT RECOVERED/NOT RESOLVED`.

**Note:** the cutoff date is an unpublished column with a fixed value. The
filter of `rows` reads it to keep the records entered on or before that date,
and the end date reads it to hide a later end, so moving the cutoff is one
edit and the two can never disagree. A record with no entry date is not known
to have been entered by the cutoff, and is left out.
