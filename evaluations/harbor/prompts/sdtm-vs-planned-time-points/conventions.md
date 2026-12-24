Following CDISC SDTM standards, use the provided DM, ODM, and VS_MAPPING
datasets to create a VS dataset with one record per collected vital-signs
result.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, USUBJID, VSSEQ, VSTESTCD, VSTEST, VSORRES, VSORRESU,
VSSTRESC, VSSTRESN, VSSTRESU, VISIT, VSDTC, VSDY, VSTPT, VSTPTNUM, VSELTM,
VSTPTREF, VSRFTDTC

DOMAIN is "VS". VISIT is "DAY 1" on every record. VSTPT is "PRE-DOSE", "30 MIN
POST-DOSE", "1 H POST-DOSE", or "4 H POST-DOSE". VSTPTNUM is 1, 2, 3, or 4 in
schedule order. VSELTM is in ISO 8601 duration form: "-PT15M", "PT30M", "PT1H",
or "PT4H". VSTPTREF is "FIRST DOSE". VSTESTCD is "PULSE", "SYSBP", or "DIABP".
VSSTRESC has no decimal point for a whole number.
VSDY is the study day of the collection datetime, counted from the subject's
reference start date in DM as day 1, with no day 0 (the day before it is day
-1), or has no value.

Read the source datasets from /app/input and save the completed dataset as
/app/output/vs.csv.
