Following CDISC ADaM standards, use the provided ADSL and VS datasets to create
an ADVS dataset with one record per subject per parameter per treatment
cycle.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, PARAMCD, PARAM, AVISITN, ADT, AVAL

Each VS record gives three records, one for each parameter. PARAMCD is
"WEIGHT" with PARAM "Weight (kg)", "DOSEWT" with PARAM "Weight Used for
Dosing (kg)", or "BSA" with PARAM "Body Surface Area for Dosing (m^2)".
AVISITN is the cycle number in VISITNUM and ADT is the collection date in
VSDTC, on all three records.

On the WEIGHT record, AVAL is the collected weight in kilograms in
VSSTRESN, and has no value when the weight is missing.

On the DOSEWT record, AVAL is the weight used for dosing in kilograms.
Within each study and subject, it starts with the first observed weight in
ascending cycle order. At a later cycle with a measured weight at least 10%
above or below the prior weight used for dosing, it is that measured
weight, including a change of exactly 10%. The new weight applies on the
triggering cycle too. At other cycles, including a missing weight, it is
the prior weight used for dosing.

On the BSA record, AVAL is the square root of (the weight used for dosing
times the subject's baseline height in centimetres from ADSL divided by
3600), in square metres, rounded to two decimal places.

Read the source datasets from /app/input and save the completed dataset as
/app/output/advs.csv.
