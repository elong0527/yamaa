Following CDISC ADaM standards, use the provided VS dataset to create an ADVS
dataset with one record per subject per parameter per analysis visit, plus a
last observation carried forward (LOCF) record for each visit with no
collected value.

The output dataset should contain the following columns in this order:
USUBJID, ASEQ, PARAMCD, PARAM, AVISITN, AVAL, DTYPE

PARAM is "Systolic Blood Pressure (mmHg)" for PARAMCD SYSBP and "Diastolic
Blood Pressure (mmHg)" for PARAMCD DIABP.

VS holds one record for each visit planned for a subject and parameter, with
or without a collected value. A visit it does not hold gets no record.

Every collected record is kept: AVAL is its collected value, and has no
value when nothing was collected, and DTYPE has no value. A visit with no
collected value also gets an LOCF record, with DTYPE "LOCF", whose AVAL is
the value from the closest earlier visit, in visit-number order, that has
one, for the same subject and parameter. A visit with no earlier value
gets no LOCF record. A collected value of zero is carried like any other
value. ASEQ numbers each subject's records from 1 in order of PARAMCD,
then AVISITN, the collected record before the LOCF record of the same
visit.

Read the source datasets from /app/input and save the completed dataset as
/app/output/advs.csv.
