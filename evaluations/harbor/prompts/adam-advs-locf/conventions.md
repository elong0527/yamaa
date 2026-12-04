Following CDISC ADaM standards, use the provided VS dataset to create an ADVS
dataset with one record per subject per parameter per analysis visit, plus a
last observation carried forward (LOCF) record for each visit with no
collected value.

The output dataset should contain the following columns in this order:
USUBJID, ASEQ, PARAMCD, PARAM, AVISITN, AVAL, DTYPE

PARAM is "Systolic Blood Pressure (mmHg)" for PARAMCD SYSBP and "Diastolic
Blood Pressure (mmHg)" for PARAMCD DIABP. DTYPE is "LOCF" or has no value.

Read the source datasets from /app/input and save the completed dataset as
/app/output/advs.csv.
