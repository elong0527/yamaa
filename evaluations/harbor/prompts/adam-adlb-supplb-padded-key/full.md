Following CDISC ADaM standards, use the provided LB and SUPPLB datasets to
create an ADLB dataset with one record per laboratory record.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, LBSEQ, PARAMCD, AVAL, LBCLSIG, LBCOMM

PARAMCD is the test code LBTESTCD, and AVAL is the result in standard
units, LBSTRESN. LBCLSIG and LBCOMM are the values (QVAL) of the
laboratory record's SUPPLB qualifiers named LBCLSIG and LBCOMM (QNAM), and
have no value when the record has no such qualifier. LBCLSIG is "Y" when
the investigator judged the result clinically significant and "N" when
not. Only SUPPLB records with RDOMAIN "LB" and IDVAR "LBSEQ" qualify a
laboratory record: the one with the same STUDYID and USUBJID whose LBSEQ
equals the IDVARVAL read as a number, so leading blanks in IDVARVAL do not
matter. A SUPPLB record that matches no laboratory record changes nothing.

Read the source datasets from /app/input and save the completed dataset as
/app/output/adlb.csv.
