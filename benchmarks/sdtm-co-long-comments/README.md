# Split Long Comments into 200-Character Pieces Between Words

**Goal:** derive the comment `COVAL` and its continuations `COVAL1` and
`COVAL2`.

**Input:** collected free-text comments, one record per comment, with the
subject and the comment number (`COSEQ`).

**Variables:**

- `COVAL` is the first piece of the comment, or the whole comment when it
  has 200 characters or fewer.
- `COVAL1` is the second piece; it is absent when the comment fits in one
  piece.
- `COVAL2` is the third piece; it is absent when the comment fits in two
  pieces.

**Note:** each piece holds at most 200 characters and ends after the last
whole word that fits, so no word is split between two pieces; the space at
each break belongs to neither piece. A word that ends exactly at the 200th
character fits. A comment left blank gives no comment record, and a comment
that needs a fourth piece stops the run, since three pieces hold no more.
