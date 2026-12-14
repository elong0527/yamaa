Following CDISC SDTM standards, use the provided LB_RAW dataset to create an LB
dataset with one record per collected neutrophil or hemoglobin result.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, USUBJID, LBSEQ, LBTESTCD, LBSTRESN, LBSTNRLO, LBTOXGR

DOMAIN is "LB". LBSTNRLO is the lower limit of normal the reporting
lab gave for the result, as collected. LBTOXGR is the standard
toxicity grade for the result, one of "4", "3", "2", "1", or "0",
from the CTCAE v5.0 criteria for the test; each band includes its
lower limit and excludes its upper one. Neutrophil counts (ANC, in
10^9/L) are graded as "Neutrophil count decreased": below 0.5 is
grade "4", 0.5 to below 1.0 is grade "3", 1.0 to below 1.5 is grade
"2", 1.5 to below the record's lower limit of normal is grade "1",
and at or above the lower limit of normal is grade "0". Hemoglobin
(HGB, in g/dL) is graded as "Anemia": below 8.0 is grade "3", 8.0
to below 10.0 is grade "2", 10.0 to below the record's lower limit
of normal is grade "1", and at or above the lower limit of normal
is grade "0". A result for any other test gets no record.

Read the source datasets from /app/input and save the completed dataset as
/app/output/lb.csv.
