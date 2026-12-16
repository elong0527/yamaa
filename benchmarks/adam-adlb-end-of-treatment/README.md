# Flag the End-of-Treatment Laboratory Record

**Goal:** mark each subject's end-of-treatment record for every laboratory
test (`EOTFL`), carrying the protocol endpoint qualifier it rests on
(`ENDPOINT`).

**Input:** laboratory (LB) records carry a numeric sequence number, a test
code (`LBTESTCD`), a visit number (`VISITNUM`), a collection date (`LBDTC`),
and a numeric result. Subject-level records carry the end of treatment date
(`TRTEDT`). Supplemental laboratory
qualifier (SUPPLB) records carry the same sequence as eight-character,
space-padded text, one qualifier name and value per record; only the
protocol endpoint qualifier is read.

**Variables:**

- `AVAL` is the numeric laboratory result.
- `ENDPOINT` is `Y` when a supplemental endpoint qualifier with the same
  study, subject, and sequence number marks the record; empty otherwise.
- `EOTFL` is `Y` on one record per subject and test, among the records
  collected on or before the end of treatment date: the endpoint-marked
  record when there is one, otherwise the record from the latest visit.
  Every other record is empty, including every follow-up record collected
  after the end of treatment.

**Note:** a follow-up record never carries the flag, and a subject and test
with only follow-up records has no flag. Among the records on treatment, the
endpoint qualifier decides the choice even when a later visit exists, so the
flag can sit before the subject's last visit. A group with a single record
still gets the flag. Other qualifiers on the same record, and endpoint
qualifiers for records the laboratory data does not hold, change nothing.
This selection rule is the study's own, set by its protocol and analysis
plan: the endpoint-marked record is the designated end-of-treatment
assessment, so it keeps the flag even when its result is missing, and the
end-of-treatment period ends on the end of treatment date. A study whose
end-of-treatment visit falls after the last dose, or whose summary takes the
latest result with a value within an analysis window, flags other records.
