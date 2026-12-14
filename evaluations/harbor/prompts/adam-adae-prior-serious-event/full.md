Following CDISC ADaM standards, use the provided AE dataset to create an ADAE
dataset with one record per adverse event.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, AESEQ, AEDECOD, AESER, ASTDT, PRIOR_SAEFL,
PRIOR_SAEDECOD, PRIOR_SAESEQ, FIRST_SAEDECOD, FIRST_SAESEQ, PREV_AEDECOD

AESER is "Y" on a serious event and "N" on a non-serious event. ASTDT is
AESTDTC, the date the event started. A subject's events are ordered by
ASTDT, and events with the same ASTDT by AESEQ; an event is earlier than
another when it comes before it in this order. On a serious event,
PRIOR_SAEFL, PRIOR_SAEDECOD, PRIOR_SAESEQ, FIRST_SAEDECOD, and
FIRST_SAESEQ all have no value. On a non-serious event, PRIOR_SAEFL is
"Y" when the subject has an earlier serious event, and it has no value
when the subject has no such event. PRIOR_SAEDECOD and PRIOR_SAESEQ are
the AEDECOD and the AESEQ of the subject's most recent earlier serious
event, the last of them in this order, and they have no value when the
subject has no earlier serious event. FIRST_SAEDECOD and FIRST_SAESEQ
are the AEDECOD and the AESEQ of the subject's first serious event in
this order, earlier or not, and they have no value when the subject has
no serious event. PREV_AEDECOD is the AEDECOD of the subject's event
just before in this order, whether that event is serious or not; it has
no value on the subject's first event.

Read the source datasets from /app/input and save the completed dataset as
/app/output/adae.csv.
