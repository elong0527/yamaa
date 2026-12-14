Following CDISC SDTM standards, use the provided AE, DM_RAW, DS, and EX
datasets to create a DM dataset with one record per enrolled subject.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, USUBJID, RFICDTC, RFXSTDTC, RFXENDTC, RFSTDTC, RFPENDTC,
RFENDTC

DOMAIN is "DM". Exposure, disposition, and adverse event records count
only for the subject with the same STUDYID and USUBJID.

RFXSTDTC is the earliest exposure start date, and has no value when no
exposure record of the subject carries a start date. RFXENDTC is the
latest exposure end date, and has no value when no exposure record of
the subject carries an end date. RFSTDTC is the first exposure date: the
same date as RFXSTDTC, with no value whenever RFXSTDTC has no value.

RFPENDTC is the last date the subject is known to have participated
after informed consent: the latest of the last exposure end date, the
latest disposition date, and the latest adverse event end date. Every
disposition record counts, whatever its epoch, and its date is the
record's start date. A date that has no value is left out, so a subject
with none of these dates, known only to have consented, has no value
for RFPENDTC.

RFENDTC is the end of the subject's reference period: it is the same
date as RFPENDTC, and it has no value whenever RFSTDTC has no value, so
a subject who never entered the reference period has no reference end
date.

Read the source datasets from /app/input and save the completed dataset as
/app/output/dm.csv.
