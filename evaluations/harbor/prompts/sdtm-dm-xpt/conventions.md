Following CDISC SDTM standards, use the provided DM_RAW dataset to
create a DM dataset with one record per subject.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, USUBJID, SUBJID, RFSTDTC, SITEID, AGE, AGEU, SEX, RACE,
COUNTRY

RFSTDTC is written to the minute as YYYY-MM-DDThh:mm. AGEU is fixed to
YEARS.

Read the source datasets from /app/input and save the completed dataset as
/app/output/dm.csv.
