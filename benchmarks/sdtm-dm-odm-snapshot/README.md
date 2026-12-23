# Demographics from an EDC Snapshot Export

**Goal:** build one Demographics (DM) record per subject with the birth date
(`BRTHDTC`), age (`AGE`, `AGEU`) and sex (`SEX`) collected on the
demographics form.

**Input:** the electronic data capture (EDC) system's snapshot export in
Operational Data Model (ODM) form, as a table with one row per collected
item: the study, subject, visit and form it belongs to, and its value as it
stood when the snapshot was taken. An item recorded as not collected has a
row with no value.

**Variables:**

- `SUBJID` is the subject's key in the export, and `USUBJID` joins the study
  identifier and that key with a hyphen.
- `BRTHDTC` is the birth date as far as it was collected: a year and month
  when the day was unknown, and missing when the form records the date as
  not collected.
- `AGE` is the collected age in whole years, and `AGEU` is `YEARS` whenever
  `AGE` is present.
- `SEX` is the collected sex code, `F` or `M`, as the form holds it.
