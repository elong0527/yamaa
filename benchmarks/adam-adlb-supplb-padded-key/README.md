# Supplemental Laboratory Qualifiers Joined by Sequence Number

**Goal:** carry each laboratory record's supplemental qualifiers onto its
analysis row, one column per qualifier: whether the investigator judged
the result clinically significant (`LBCLSIG`) and the investigator's
comment (`LBCOMM`).

**Input:** laboratory (LB) records with their sequence number (`LBSEQ`),
test code and result in standard units; and the supplemental qualifiers
(SUPPLB), one record per qualifier, naming the related domain (`RDOMAIN`),
the identifying variable (`IDVAR`) and its value (`IDVARVAL`), the
qualifier's name (`QNAM`) and its value (`QVAL`). `IDVARVAL` holds the
sequence number as text, and some records pad it with leading blanks to
eight characters.

**Variables:**

- `PARAMCD` and `AVAL` are the test code and the result in standard
  units.
- `LBCLSIG` is the record's `LBCLSIG` qualifier: `Y` when the
  investigator judged the result clinically significant, `N` when not;
  empty when the record has none.
- `LBCOMM` is the record's `LBCOMM` qualifier, the investigator's
  comment; empty when the record has none.

**Note:** a qualifier belongs to the laboratory record of the same subject
whose sequence number equals its `IDVARVAL` read as a number, so leading
blanks do not matter and another subject's record with the same number
never takes it. A qualifier whose laboratory record does not exist adds
nothing, and the same qualifier given twice for one record is a data
issue that stops the run.
