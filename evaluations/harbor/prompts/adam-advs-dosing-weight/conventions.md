Following CDISC ADaM standards, use the provided ADSL and VS datasets to create
an ADVS dataset with one record per subject per parameter per treatment
cycle.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, PARAMCD, PARAM, AVISITN, ADT, AVAL

PARAMCD is "WEIGHT" with PARAM "Weight (kg)", "DOSEWT" with PARAM "Weight
Used for Dosing (kg)", or "BSA" with PARAM "Body Surface Area for Dosing
(m^2)". The BSA record's AVAL is rounded to two decimal places.

Read the source datasets from /app/input and save the completed dataset as
/app/output/advs.csv.
