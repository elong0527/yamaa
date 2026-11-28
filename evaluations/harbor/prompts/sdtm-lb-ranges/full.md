Following CDISC SDTM standards, use the provided DM, LBRANGE, and LB_RAW
datasets to create an LB dataset with one record per collected test
result.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, USUBJID, LBSEQ, LBTESTCD, LBTEST, LBSTRESN, LBSTRESU,
LBSTNRLO, LBSTNRHI, LBNRIND

DOMAIN is "LB". LBTESTCD, LBTEST, LBSTRESN, and LBSTRESU are carried
from LB_RAW, so a result keeps its own unit whether or not it has a
reference range. The record's test code and the subject's sex in DM
together select the reference entry in LBRANGE. LBSTNRLO is that
entry's lower limit, and LBSTNRHI is its upper limit. The entry's UNIT
is the unit of its limits, and it is the same as the result's unit.
When no entry matches the record's test code and the subject's sex,
LBSTNRLO and LBSTNRHI have no value. LBNRIND is "LOW" when the result
is below the lower limit, "HIGH" when it is above the upper limit, and
"NORMAL" otherwise. LBNRIND has no value when the result or either
limit has no value. A record whose result was not collected still
carries its lower and upper limits.

Read the source datasets from /app/input and save the completed dataset as
/app/output/lb.csv.
