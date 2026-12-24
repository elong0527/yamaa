Following CDISC SDTM standards, use the provided DM and ODM datasets to create
an SV dataset with one record per subject per visit.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, USUBJID, SVSEQ, VISIT, VISITNUM, VISITDY, SVSTDTC, SVENDTC,
SVSTDY, SVENDY, TAETORD, EPOCH, SVUPDES

DOMAIN is "SV" on every record. SVSTDY is the study day of the visit start and
SVENDY the study day of the visit end, each counted from the subject's RFSTDTC
in DM as day 1, with no day 0: the day before it is day -1.

Read the source datasets from /app/input and save the completed dataset as
/app/output/sv.csv.
