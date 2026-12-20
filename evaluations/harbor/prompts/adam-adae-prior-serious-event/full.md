Following CDISC ADaM standards, use the provided AE dataset to create an ADAE
dataset with one record per adverse event.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, AESEQ, AEDECOD, AESER, ASTDT, PRSAEFL,
PRSAEDCD, PRSAESEQ, FSAEDCD, FSAESEQ, PRVAEDCD

AESER is "Y" on a serious event and "N" on a non-serious event. ASTDT is
AESTDTC, the date the event started. A subject's events are ordered by
ASTDT, and events with the same ASTDT by AESEQ; an event is earlier than
another when it comes before it in this order. On a serious event,
PRSAEFL, PRSAEDCD, PRSAESEQ, FSAEDCD, and
FSAESEQ all have no value. On a non-serious event, PRSAEFL is
"Y" when the subject has an earlier serious event, and it has no value
when the subject has no such event. PRSAEDCD and PRSAESEQ are
the AEDECOD and the AESEQ of the subject's most recent earlier serious
event, the last of them in this order, and they have no value when the
subject has no earlier serious event. FSAEDCD and FSAESEQ
are the AEDECOD and the AESEQ of the subject's first serious event in
this order, earlier or not, and they have no value when the subject has
no serious event. PRVAEDCD is the AEDECOD of the subject's event
just before in this order, whether that event is serious or not; it has
no value on the subject's first event.

Read the source datasets from /app/input and save the completed dataset as
/app/output/adae.csv.
