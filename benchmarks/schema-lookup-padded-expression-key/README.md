# Match a Numeric Sequence to a Padded Supplemental Key

**Goal:** carry the supplemental value onto each laboratory row (`QVAL`,
`QVAL_NAMED`) through one lookup whose key writes the row's sequence
number as padded text.

**Input:** one `spec.yaml` over laboratory records with a numeric
sequence number and supplemental records carrying the same sequence as
eight-character, space-padded text. Two subjects may share a sequence
number. Two row templates split the laboratory records at sequence 200,
and both read the lookup.

**Variables:**

- `QVAL` is the value of the supplemental record whose study, subject and
  padded sequence all match, read while each row template builds its
  rows; empty when nothing matches.
- `QVAL_NAMED` holds the same value from the same match, read again once
  every laboratory row exists; empty when nothing matches.

**Note:** the key pads the sequence with spaces to eight characters and
compares the text exactly, so a zero-padded key does not match, and a
supplemental record with no laboratory record changes nothing. Rows in
both sequence ranges, and both reads, use the same match.
