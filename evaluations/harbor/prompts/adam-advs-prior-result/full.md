Following CDISC ADaM standards, use the provided VS dataset to create an ADVS
dataset with one record per collected character-result row.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, VSSEQ, PARAMCD, PARAM, AVISITN, AVALC, PRVAVALC

PARAM is "Systolic Blood Pressure Interpretation" for PARAMCD SYSBPINT and
"Diastolic Blood Pressure Interpretation" for PARAMCD DIABPINT.

PRVAVALC is the closest earlier non-blank AVALC for the same subject and
parameter, never the row's own AVALC. Within a parameter, rows are ordered
by AVISITN, with a missing AVISITN last, and rows sharing an AVISITN, or
both missing one, keep their collected order. Blank results are skipped,
so the closest earlier non-blank AVALC may lie beyond consecutive blank
rows, but it never comes from another parameter. PRVAVALC has no value
when no earlier row of the parameter has a non-blank AVALC.

Read the source datasets from /app/input and save the completed dataset as
/app/output/advs.csv.
