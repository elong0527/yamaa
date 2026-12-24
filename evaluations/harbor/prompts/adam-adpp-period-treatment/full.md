Following CDISC ADaM standards, use the provided ADSL, EX and PP datasets to
create an ADPP dataset with one record per subject, analyte, parameter and
reference date and time.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, PARCAT1, PARAMCD, PARAM, PPRFTDTC, APERIOD, TRTA, DOSEA,
DOSEU, AVAL, AVALU

PPRFTDTC is the parameter's reference date and time as PP writes it, without
seconds. APERIOD is the subject's analysis period in ADSL whose start and end
date and time (AP01SDTM to AP01EDTM, AP02SDTM to AP02EDTM), both included,
hold the parameter's reference date and time, and TRTA is the actual
treatment ADSL records for that period (TRT01A or TRT02A). A reference time
in no period leaves both without a value. DOSEA and DOSEU are the dose and
unit of the subject's dose in EX that starts exactly at the reference date
and time: a dose earlier or later on the same day is not the parameter's
dose. A parameter with no such dose keeps its record, its period and its
treatment, and DOSEA and DOSEU have no value on it.

Read the source datasets from /app/input and save the completed dataset as
/app/output/adpp.csv.
