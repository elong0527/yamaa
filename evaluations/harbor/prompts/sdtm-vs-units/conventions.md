Following CDISC SDTM standards, use the provided VS_RAW dataset to create a VS
dataset with one record per collected vital-signs measurement or test recorded
as not done.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, USUBJID, VSSEQ, VISIT, VSTESTCD, VSTEST, VSORRES, VSORRESU,
VSSTRESN, VSSTRESC, VSSTRESU, VSSTAT

DOMAIN is "VS". VSTESTCD is the test code as collected: "HEIGHT",
"WEIGHT", or "TEMP". VSTEST is the test name as collected: "Height",
"Weight", or "Temperature". VSORRES is the collected result exactly
as collected, as text: a collected 37.0 stays 37.0. VSSTRESC is
rounded to ten decimals with trailing zeros dropped and no decimal
point for a whole number. VSSTAT is
"NOT DONE" or has no value.

Read the source datasets from /app/input and save the completed dataset as
/app/output/vs.csv.
