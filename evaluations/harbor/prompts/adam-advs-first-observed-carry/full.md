Following CDISC ADaM standards, use the provided VS and ADSL datasets to
create an ADVS dataset with one record per subject per parameter per visit.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, PARAMCD, PARAM, AVISITN, ADT, TRTSDT, AVAL, ABLFL, BASE

PARAM is "Systolic Blood Pressure (mmHg)" for PARAMCD SYSBP and "Diastolic
Blood Pressure (mmHg)" for PARAMCD DIABP.

Every record of the VS dataset appears once in the output, including a
visit with no collected result, where AVAL has no value. ADT is the VS
measurement date, and TRTSDT is the subject's date of first study
treatment from ADSL. The baseline is the first observed result before
treatment: ABLFL is "Y" on the subject's first visit, by visit number,
with a collected result and ADT on or before TRTSDT, and has no value on
every other record. A result dated on the TRTSDT day counts, and a
result dated after TRTSDT is never the baseline. BASE is the AVAL of
that baseline record, on every record of the subject and parameter, the
visits before it included. BASE has no value at any visit for a subject
and parameter with no collected result on or before TRTSDT. The baseline
never crosses subjects or parameters.

Read the source datasets from /app/input and save the completed dataset as
/app/output/advs.csv.
