Following CDISC SDTM standards, use the provided CO_RAW dataset to create a CO
dataset with one record per subject per collected comment number.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, USUBJID, COSEQ, COVAL, COVAL1, COVAL2

DOMAIN is "CO". The comment text is held in pieces of at most 200 characters,
each ending after the last whole word that fits.

Read the source datasets from /app/input and save the completed dataset as
/app/output/co.csv.
