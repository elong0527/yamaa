Following CDISC ADaM standards, use the provided CO and DM datasets to create
an ADSL dataset with one record per subject.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, CMNT, CMNT1, CMNTFL

A comment split across COVAL and COVAL1 joins back with one space, and a
subject's comments join in COSEQ order, separated by a semicolon and a
space ("; "). CMNT keeps commas, quotation marks and line breaks
unchanged, or has no value. CMNT and CMNT1 each hold at most 200
characters and break between words. CMNTFL is "Y" or "N".

Read the source datasets from /app/input and save the completed dataset as
/app/output/adsl.csv.
