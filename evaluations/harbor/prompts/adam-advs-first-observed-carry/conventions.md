Following CDISC ADaM standards, use the provided VS and ADSL datasets to
create an ADVS dataset with one record per subject per parameter per visit.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, PARAMCD, PARAM, AVISITN, ADT, TRTSDT, AVAL, ABLFL, BASE

PARAM is "Systolic Blood Pressure (mmHg)" for PARAMCD SYSBP and "Diastolic
Blood Pressure (mmHg)" for PARAMCD DIABP. ABLFL is "Y" or has no value.

Read the source datasets from /app/input and save the completed dataset as
/app/output/advs.csv.
