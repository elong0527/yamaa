Following CDISC SDTM standards, use the provided CO_RAW dataset to create a CO
dataset with one record per subject per collected comment number.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, USUBJID, COSEQ, COVAL, COVAL1, COVAL2

DOMAIN is "CO". COSEQ is the comment number as collected, not renumbered. A
comment left blank gives no CO record.

The comment text is held in pieces of at most 200 characters, each ending
after the last whole word that fits, so no word is broken across two pieces;
the space at each break belongs to neither piece. A word that ends exactly at
the 200th character fits.

- COVAL is the first piece, or the whole comment when it has 200 characters
  or fewer.
- COVAL1 is the second piece; it has no value when the comment fits in one
  piece.
- COVAL2 is the third piece; it has no value when the comment fits in two
  pieces.

Read the source datasets from /app/input and save the completed dataset as
/app/output/co.csv.
