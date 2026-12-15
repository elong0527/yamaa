# Repeated Concomitant Medications from ODM

**Goal:** create one CM record per reported medication course from long-form
Operational Data Model (ODM) item data.

**Input:** each collected item has its own ODM row. Items belonging to one
medication course share the subject, visit, visit repeat, and form repeat
identifiers. Items from other forms contribute no CM record.

**Variables:**

- `CMSEQ` orders courses within a subject by visit (screening before
  baseline), visit repeat, and form repeat.
- `CMTRT` keeps the medication name exactly as reported. A course whose name
  was left blank still gives a record, so its dates, route and indication are
  kept, and its `CMTRT` is `UNKNOWN`, since every medication record needs a
  name.
- `CMSTDTC` and `CMENDTC` come from the same medication occurrence; an
  ongoing course has a blank end date.
- `CMROUTE` and `CMINDC` keep that occurrence's route and indication.

**Note:** A form repeat number reused at a later visit starts a separate
course, and a medication reported in two courses gives two records.
