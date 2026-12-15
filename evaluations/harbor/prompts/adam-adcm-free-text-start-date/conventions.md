Following CDISC ADaM standards, use the provided CM_RAW dataset to create an
ADCM dataset with one record per concomitant medication, identified by USUBJID
and CMSEQ.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, CMSEQ, CMTRT, CMSTDAT, ASTDTC, ASTDT, ASTDTF

ASTDTC is ISO 8601 text, "YYYY-MM-DD" or "YYYY-MM", or has no value. ASTDTF
is "D" or has no value.

Read the source datasets from /app/input and save the completed dataset as
/app/output/adcm.csv.
