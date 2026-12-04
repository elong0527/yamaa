Following CDISC ADaM standards, use the provided VS dataset to create an ADVS
dataset with one record per collected character-result row.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, VSSEQ, PARAMCD, PARAM, AVISITN, AVALC, PRVAVALC

PARAM is "Systolic Blood Pressure Interpretation" for PARAMCD SYSBPINT and
"Diastolic Blood Pressure Interpretation" for PARAMCD DIABPINT.

Read the source datasets from /app/input and save the completed dataset as
/app/output/advs.csv.
