# Event Findings

**Goal:** derive `FASEQ`, `FASPID`, `FATESTCD`, `FATEST`, `FAOBJ`,
`FACAT`, `FAORRES`, `FAORRESU`, `FASTRESC`, `FASTRESN`, `FASTRESU`,
and `FADTC` for findings collected about individual adverse events on
a supplementary form, in Findings About (FA).

**Input:** long-form Operational Data Model (ODM) item data: one row per
collected item, identified by study (`StudyOID`), subject (`SubjectKey`),
event (`StudyEventOID` plus its repeat key), item group, and item
(`ItemOID`), with the collected answer in `Value`. Each adverse event is one
event occurrence, and the findings collected about it ride on the same
occurrence. The findings form's `IT.FA.AESPID` item names the adverse
event it is about by that event's sponsor-defined identifier (the AE
form's `IT.AE.AESPID`, which becomes `AESPID`), and the event's term is
the `IT.AE.AETERM` item on that same occurrence. The study and subject
identifiers come straight from the ODM rows; no demographics input is
needed.

**Variables:**

- `FASEQ` numbers the subject's records by linked event, then by test
  order (`LOC`, `SIZE`, `BIOPSY`); the collected result breaks any
  remaining ties so the numbering is fully determined.
- `FASPID` is the event number the findings form records
  (`IT.FA.AESPID`), one value for all the findings about one event.
  This sponsor numbers the findings with the event's own number, so
  here it matches that event's `AESPID`; SDTM does not require the two
  to be equal.
- `FATESTCD` is `LOC` for the location record, `SIZE` for the size
  record, and `BIOPSY` for the biopsy record. A test with no answer on
  the form has no record.
- `FATEST` is `Location`, `Size`, and `Biopsied` respectively.
- `FAOBJ` is the event term of the linked adverse event, read from the
  `IT.AE.AETERM` item on the same event occurrence. Every emitted finding
  must carry that term; an event with no findings needs none.
- `FACAT` is always `AE`.
- `FAORRES` is the answer as recorded on the form.
- `FAORRESU` is the size unit, on `SIZE` records only.
- `FASTRESC` copies `FAORRES`.
- `FASTRESN` is the measured size as a number, on `SIZE` records
  only.
- `FASTRESU` is the size unit, on `SIZE` records only.
- `FADTC` is the date the findings form was collected.

**Note:** an adverse event with no findings form has no FA records. Two
events can share the same term, so `FAOBJ` alone does not distinguish
them; `FASPID` keeps each event's findings apart. Neither variable is the
link itself, and FA here carries no link variable such as `FALNKID`: the
link between the two domains lives in the separate related records dataset
(RELREC), which is not built here. There the findings are named by
`FASPID` and the event by its `AESEQ` or its `AESPID`. A finding whose
event term is absent stops the run.
