Following CDISC ADaM standards, use the provided AE dataset to create an ADAE
dataset with one record per adverse event.

The output dataset should contain the following columns in this order:
STUDYID, USUBJID, AESEQ, AESPID, ASTDT, ASTDTM, REVIEWFL

ASTDT is the date of the collected start (AESTDTC), whether or not a time
follows it; it has no value when AESTDTC has no value. ASTDTM is AESTDTC
as a date and time, a start collected without seconds falling on second
zero, when AESTDTC holds a time; it has no value when AESTDTC holds a date
alone or has no value.

REVIEWFL is "Y" when the event meets all three review criteria, and "N"
otherwise:
- the review window: the event started from 09:30 on 1 January 2025
  through the end of 31 January 2025. A start on 1 January is in the
  window only when its time was collected and is 09:30 or later; a start
  collected as 1 January without a time cannot be shown in the window. A
  start from 2 to 31 January is in the window, with or without a time;
- the infusion-reaction log: AESPID begins with the literal text "INF_",
  where the underscore is a literal character, so an AESPID beginning
  "INFC_" does not qualify;
- fever: the highest temperature (MAXTEMP) is 38.0 or higher.

An event with no start, or with no MAXTEMP, has REVIEWFL "N".

Read the source datasets from /app/input and save the completed dataset as
/app/output/adae.csv.
