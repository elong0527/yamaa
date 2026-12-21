# Keep Investigator Comments Exactly as Collected

**Goal:** keep each subject's investigator comments in `CMNT` and its
continuation `CMNT1`, and whether any was collected in `CMNTFL`.

**Input:** demographics (DM) rows listing the subjects, plus SDTM
comments (CO) records, one per comment, carrying the comment text
(`COVAL`), its continuation (`COVAL1`) and the comment's sequence
number (`COSEQ`). A comment longer than the 200 characters a transport
file allows continues in `COVAL1`, split between words.

**Variables:**

- `CMNT` is the subject's comments exactly as the investigator
  recorded them: a comma inside a comment, quotation marks around a
  subject's own words, and a line break in the middle of a comment all
  reach the result unchanged. A comment split across `COVAL` and
  `COVAL1` is joined back with one space; an empty `COVAL1`, quoted or
  not, adds nothing. A subject's comments are joined in `COSEQ` order,
  separated by a semicolon and a space. When the joined comments are
  longer than 200 characters, `CMNT` holds the first piece. It is
  absent when the subject has no comment.
- `CMNT1` is the second piece of the joined comments; it is absent when
  they fit in `CMNT`.
- `CMNTFL` is `Y` when the subject has a comment and `N` when none was
  collected.

**Note:** a transport file allows no text value longer than 200
characters, in ADaM as in SDTM. Each piece holds at most 200 characters
and ends after the last whole word that fits, so no word is split
between `CMNT` and `CMNT1`; the space at the break belongs to neither
piece. A word that ends exactly at the 200th character fits. Comments
that need a third piece stop the run, since two pieces hold no more.
