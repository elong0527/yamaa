# Query Membership Flags

**Goal:** group each adverse event by safety topic, showing which
coded term falls under two Standardized MedDRA Query (SMQ) groupings
and one sponsor-defined customized query (CQ) grouping.

**Input:** one row per collected adverse event with the reported term
`AETERM` and the Medical Dictionary for Regulatory Activities
(MedDRA) coded term `AEDECOD`, which every event carries. A query
dictionary lists each coded term under its query groupings: the
standardized queries as MedDRA version 27.1 defines them, reduced to
the terms the study coded, and the sponsor's own grouping.

**Variables:**

Each query grouping has its own fixed set of columns.

- `SMQ01NAM`: name of the first standardized query grouping the
  coded term belongs to; empty when the term is not in it.
- `SMQ01CD`: dictionary code of the first standardized query
  grouping; empty when the term is not in it.
- `SMQ01SC`: whether membership is broad or narrow scope
  (BROAD/NARROW); empty when the term is not in it.
- `SMQ02NAM`: name of the second standardized query grouping the
  coded term belongs to; empty when the term is not in it.
- `SMQ02CD`: dictionary code of the second standardized query
  grouping; empty when the term is not in it.
- `SMQ02SC`: whether membership is broad or narrow scope
  (BROAD/NARROW); empty when the term is not in it.
- `CQ01NAM`: name of the sponsor-defined grouping the term belongs
  to; empty when not listed. No code or scope applies.

**Note:** an event can sit in a standardized grouping and in the
sponsor grouping at the same time, each shown in its own place:
Stevens-Johnson syndrome carries both the skin-reaction grouping and
the sponsor grouping. Two events with the same coded term always show
the same grouping entries: both nausea events carry the sponsor
grouping.
