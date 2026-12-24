Following CDISC ADaM standards, use the provided DM and ODM datasets to create
an ADSL dataset with one record per subject.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, RANDDT, RANDDY, RANDDTC

RANDDT is the collected randomization date. When no date was collected
but the randomization moment RANDDTTM was, RANDDT is the date of that
moment. RANDDT has no value when neither was collected. RANDDY is the
study day of RANDDT, counted from RFSTDTC, the subject's reference start
date, as day 1, with no day 0: the day before it is day -1. RANDDY has
no value when RANDDT or RFSTDTC has no value. RANDDTC is the collected
randomization moment RANDDTTM written as text at whole-second precision,
the date and time joined by T and the seconds always shown, so a moment
collected as 10:30 is written 10:30:00. RANDDTC has no value when no
moment was collected.

Read the source datasets from /app/input and save the completed dataset as
/app/output/adsl.csv.
