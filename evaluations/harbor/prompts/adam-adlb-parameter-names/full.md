Following CDISC ADaM standards, use the provided LB dataset to create an ADLB
dataset with one record per laboratory result.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, LBSEQ, PARAMCD, PARAM, VISITNUM, VISIT, ADY, AVISITN,
AVISIT, AVAL

PARAMCD is the laboratory test code. PARAM is
'Alanine Aminotransferase (U/L)' for ALT and
'Aspartate Aminotransferase (U/L)' for AST. ADY is the study day LBDY. A
scheduled visit has a whole visit number and an unscheduled visit a decimal
one. A result from a scheduled visit has its visit number as AVISITN,
whatever its study day. A result from an unscheduled visit has AVISITN 1 when
ADY is 1 or earlier, 2 when ADY is 2 through 21, and 99 otherwise. AVISIT is
'Baseline' for AVISITN 1, 'Week 2' for 2 and 'Unscheduled' for 99. AVAL is
the numeric standard result, not rounded.

Read the source datasets from /app/input and save the completed dataset as
/app/output/adlb.csv.
