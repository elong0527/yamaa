Following CDISC SDTM standards, use the provided MH_FORM dataset to create an
MH dataset with one record per condition reported on the form.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, MHSEQ, MHTERM, MHSTDTC, MHENDTC, MHENRTPT, MHENTPT

MHSEQ is the sequence number of the condition as numbered on the form.
MHSTDTC is the start of the condition at the precision recorded: the
year alone (for example "2015") when only the year was recorded, or the
year and month (for example "2019-03") when the month was recorded too.
MHSTDTC has no value when no start year was recorded. A condition still
active at the screening visit carries no end date: the ongoing answer
is the record of its end status. MHENRTPT is "ONGOING" when the answer
to the ongoing question (MHONGO) is "Y". Otherwise, when an end date
was recorded, MHENRTPT is "BEFORE" when it comes before the screening
visit date recorded on the form, "COINCIDENT" when it is the same day,
and "AFTER" when it comes later. When no end date was recorded, an
ongoing answer of "N" gives "BEFORE", since the condition had ended by
screening, and an unanswered question leaves MHENRTPT with no value.
MHENTPT is "SCREENING" when MHENRTPT has a value, and has no value when
there is no end reference.

Read the source datasets from /app/input and save the completed dataset as
/app/output/mh.csv.
