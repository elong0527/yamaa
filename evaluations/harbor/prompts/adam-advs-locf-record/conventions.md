Following CDISC ADaM standards, use the provided PLAN and VS datasets to create
an ADVS dataset with one record per subject per parameter per planned visit.

The output dataset should contain the following columns in this order:
USUBJID, PARAMCD, PARAM, AVISITN, AVAL, ADT, SRCSEQ, DTYPE

PARAM is "Systolic Blood Pressure (mmHg)" for PARAMCD SYSBP and "Diastolic
Blood Pressure (mmHg)" for PARAMCD DIABP. DTYPE is "LOCF" or has no value.

Read the source datasets from /app/input and save the completed dataset as
/app/output/advs.csv.
