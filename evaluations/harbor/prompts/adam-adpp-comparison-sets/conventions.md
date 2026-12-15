Following CDISC ADaM standards, use the provided ADSL, COMPARE, and PP datasets
to create an ADPP dataset with one record per subject, parameter, and period.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, PARAMCD, PARAM, APERIOD, TRTA, TRTSEQP, AVAL, ANL01FL,
ANL02FL

PARAM is "Max Conc (ng/mL)" for CMAX and "AUC Infinity Obs (h*ng/mL)" for
AUCIFO. ANL01FL is "Y" or has no value, and ANL02FL is "Y" or has no value.

Read the source datasets from /app/input and save the completed dataset as
/app/output/adpp.csv.
