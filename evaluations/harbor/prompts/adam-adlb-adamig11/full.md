Following CDISC ADaM standards, use the provided ADSL and LB datasets to create
an ADLB dataset with one record per subject per parameter per collection date.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, PARAMCD, PARAM, ADT, TRT01A, ADY, AVAL, ABLFL, BASE, CHG

Use ADaMIG 1.1.
PARAM is "Alanine Aminotransferase (U/L)".
ADT is the date part of the collection date and time, LBDTC.
ADY is the study day of ADT, counted from the subject's first treatment date in
ADSL as day 1, with no day 0: the day before it is day -1.
ABLFL is "Y" on the latest record with a result on or before the subject's
first treatment date, for the same study, subject, and parameter, and has no
value on every other record.
BASE is the AVAL of the record with ABLFL "Y", repeated on every record for the
same study, subject, and parameter.
BASE has no value when no record is flagged "Y" for that study, subject, and
parameter.
CHG is AVAL minus BASE on every record other than the baseline record,
including a record collected before the baseline record. CHG has no value on
the baseline record and when BASE has no value.
BASE and CHG are not rounded.

Read the source datasets from /app/input and save the completed dataset as
/app/output/adlb.csv.
