Following CDISC ADaM standards, use the provided ADSL, COMPARE, and PP datasets
to create an ADPP dataset with one record per subject, parameter, and period.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, PARAMCD, PARAM, APERIOD, TRTA, TRTSEQP, AVAL, ANL01FL,
ANL02FL

PARAMCD is the parameter code PPTESTCD, and PARAM is "Max Conc (ng/mL)"
for CMAX and "AUC Infinity Obs (h*ng/mL)" for AUCIFO. APERIOD is the
period, 1, 2 or 3, whose start and end dates in ADSL (AP01SDT and AP01EDT
for period 1, and so on) hold the date of the dose the profile follows,
the date part of PPRFTDTC. TRTA is the treatment ADSL records as actually
given in that period (TRT01A for period 1, and so on). AVAL is the result
in standard units, PPSTRESN, and has no value when the parameter could not
be calculated. TRTSEQP is the subject's planned sequence of treatments.
ANL01FL is "Y" on the records comparison 1 uses and has no value on every
other record, and ANL02FL is "Y" on the records comparison 2 uses and has
no value on every other record. A record is used by a comparison when its
treatment is one of the comparison's two treatments, its own AVAL is
evaluable, and the same subject has an evaluable AVAL for the same
parameter under the comparison's other treatment. The two treatments of a
comparison are the test treatment and the reference treatment COMPARE
lists for it. An evaluable AVAL is present and greater than zero. A value
that is missing or zero also takes its partner record out of that
comparison. Pairs are judged per parameter, so a subject can be in a
comparison for one parameter and out of it for another. A treatment that
is the test treatment of one comparison and the reference treatment of the
other can carry both flags. Every record stays in the dataset.

Read the source datasets from /app/input and save the completed dataset as
/app/output/adpp.csv.
