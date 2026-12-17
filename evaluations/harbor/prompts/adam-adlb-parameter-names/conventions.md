Following CDISC ADaM standards, use the provided LB dataset to create an ADLB
dataset with one record per laboratory result.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, LBSEQ, PARAMCD, PARAM, VISITNUM, VISIT, ADY, AVISITN,
AVISIT, AVAL

PARAM is 'Alanine Aminotransferase (U/L)' for ALT and
'Aspartate Aminotransferase (U/L)' for AST. AVISIT is 'Baseline' for
AVISITN 1, 'Week 2' for 2 and 'Unscheduled' for 99. A scheduled visit has a
whole visit number and an unscheduled visit a decimal one. AVAL is not
rounded.

Read the source datasets from /app/input and save the completed dataset as
/app/output/adlb.csv.
