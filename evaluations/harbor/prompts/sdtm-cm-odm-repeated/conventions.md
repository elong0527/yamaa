Following CDISC SDTM standards, use the provided ODM dataset to create a CM
dataset with one record per reported medication course.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, USUBJID, CMSEQ, CMTRT, CMSTDTC, CMENDTC, CMROUTE, CMINDC

DOMAIN is "CM". CMTRT is the medication name as reported, or "UNKNOWN".

Read the source datasets from /app/input and save the completed dataset as
/app/output/cm.csv.
