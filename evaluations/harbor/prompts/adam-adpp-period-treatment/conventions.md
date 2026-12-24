Following CDISC ADaM standards, use the provided ADSL, EX and PP datasets to
create an ADPP dataset with one record per subject, analyte, parameter and
reference date and time.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, PARCAT1, PARAMCD, PARAM, PPRFTDTC, APERIOD, TRTA, DOSEA,
DOSEU, AVAL, AVALU

PPRFTDTC is written as in PP, without seconds. APERIOD and TRTA come from the
ADSL period that holds the reference date and time, and DOSEA and DOSEU from
the dose that starts exactly at it.

Read the source datasets from /app/input and save the completed dataset as
/app/output/adpp.csv.
