Following CDISC SDTM standards, use the provided DS_RAW dataset to create a DS
dataset with one record per collected disposition record.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, USUBJID, DSSEQ, DSDECOD, DSCAT, DSDTC

DOMAIN is "DS". STUDYID is the study identifier as given, and USUBJID
is the subject identifier as given. DSDECOD is the recorded outcome:
"INFORMED CONSENT OBTAINED", "RANDOMIZED", "COMPLETED", "ADVERSE EVENT",
or "SCREEN FAILURE". DSCAT is "PROTOCOL MILESTONE" when the outcome is
"INFORMED CONSENT OBTAINED" or "RANDOMIZED", and "DISPOSITION EVENT"
for any other outcome. DSDTC is the collection date in ISO 8601 exactly
as collected: a date collected as a year and a month stays partial and
is not completed to a day. DSSEQ numbers a subject's records from 1 in
the time order of their collection dates, earliest first; a date
collected as a year and a month takes its place by that month.

Read the source datasets from /app/input and save the completed dataset as
/app/output/ds.csv.
