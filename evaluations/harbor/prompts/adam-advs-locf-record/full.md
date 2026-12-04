Following CDISC ADaM standards, use the provided PLAN and VS datasets to create
an ADVS dataset with one record per subject per parameter per planned visit.

The output dataset should contain the following columns in this order:
USUBJID, PARAMCD, PARAM, AVISITN, AVAL, ADT, SRCSEQ, DTYPE

PARAM is "Systolic Blood Pressure (mmHg)" for PARAMCD SYSBP and "Diastolic
Blood Pressure (mmHg)" for PARAMCD DIABP.

AVAL is the latest non-missing result selected for analysis at or before
the planned visit, within the same subject and parameter. An observation
is selected for analysis when its ANL01FL is "Y". The latest observation
is the one with the highest visit number, then the highest VSSEQ within
that visit. A result of zero counts as a collected result. ADT is the
date and SRCSEQ the VSSEQ of the same observation that gives AVAL. A
missing date stays missing even when an earlier observation has a date.
DTYPE is "LOCF" when that observation comes from an earlier visit than
the planned visit, and has no value when it comes from the planned visit
itself. With no such observation, AVAL, ADT, SRCSEQ, and DTYPE have no
value.

Read the source datasets from /app/input and save the completed dataset as
/app/output/advs.csv.
