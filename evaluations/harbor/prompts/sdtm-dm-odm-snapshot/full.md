Following CDISC SDTM standards, use the provided ODM dataset to create a DM
dataset with one record per subject.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, USUBJID, SUBJID, BRTHDTC, AGE, AGEU, SEX

The ODM dataset is a snapshot export with one row per collected item: the
item's current value, or no value when the item was recorded as not
collected. STUDYID is the study OID and SUBJID is the subject key, each as
given, and USUBJID is the study OID and the subject key joined by a hyphen.
BRTHDTC is the IT.DM.BRTHDAT item's value as collected, a year and month
when the day is unknown, and has no value when the item has none. AGE is the
IT.DM.AGE item's value, and AGEU is "YEARS" whenever AGE has a value. SEX is
the IT.DM.SEX item's value.

Read the source datasets from /app/input and save the completed dataset as
/app/output/dm.csv.
