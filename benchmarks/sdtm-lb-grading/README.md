# CTCAE v5.0 Grading

**Goal:** build one laboratory record per collected neutrophil or
hemoglobin result, carrying `LBTESTCD`, `LBSTRESN`, `LBSTNRLO` and
`LBTOXGR` from the Common Terminology Criteria for Adverse Events
(CTCAE) v5.0 criteria for that test, judged against the reporting
lab's own reference range.

**Input:** collected laboratory results with test, standardized
numeric result, the lower limit of normal the reporting lab gave
for the result, and an independently recorded grade confirming
the assigned grade.

**Variables:**

- `LBSEQ` is the sequence number as collected; the records are
  listed by subject, then `LBSEQ`.
- `LBTESTCD` is the test short name as collected: `ANC` (absolute
  neutrophil count) or `HGB` (hemoglobin).
- `LBSTRESN` is the standardized numeric result as collected.
- `LBSTNRLO` is the lab's lower limit of normal as collected, in
  the same units as the result.
- `LBTOXGR` is the standard toxicity grade for the result, one of
  `4`, `3`, `2`, `1`, or `0`. Each band includes its lower limit
  and excludes its upper one. Grade 1 runs from the grade 2 limit
  up to below the lab's lower limit of normal, and a result at or
  above that limit is grade 0.

**Note:** neutrophil counts are graded as CTCAE "Neutrophil count
decreased", in 10^9/L: below 0.5 is grade 4, 0.5 to below 1.0 is
grade 3, 1.0 to below 1.5 is grade 2, whatever the lab's limit.
Hemoglobin is graded as CTCAE "Anemia", in g/dL: below 8.0 is
grade 3 and 8.0 to below 10.0 is grade 2; its grade 4 is defined
by life-threatening consequences, not by a laboratory value, so a
hemoglobin result grades at most 3. The lower limit of normal
comes from each record, so the same value can be grade 1 at one
lab and grade 0 at another, and a lab's sex- or age-specific
limits carry into the grade. A result for any other test gets no
record. A missing result, a result at or above the grade 2 limit
without a lower limit of normal, or an assigned grade that differs
from the independently recorded one stops the run.
