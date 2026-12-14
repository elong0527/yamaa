# Code medications against WHODrug

**Goal:** code reported medication names with the World Health
Organization drug dictionary (WHODrug), carrying the coder's chosen
drug record and Anatomical Therapeutic Chemical (ATC) class into CM.

**Input:** ODM item data for the medication log: each reported
medication is one repeat of the `IG.CM` item group, the reported name
is item `IT.CM.CMTRT`, the indication item `IT.CM.CMINDC`, and the
repeat number becomes `CMSEQ`; the coder's WHODrug coding output
(chosen drug record and ATC code per collected record); and a WHODrug
dictionary extract.

**Variables:**

- `CMTRT` is the medication name as reported, kept exactly as
  written.
- `CMDECOD` is the preferred name of the drug record the coder chose
  for the reported name; blank when the verbatim is not yet coded.
- `CMINDC` is the indication reported with the medication, as written.
- `CMCLAS` is the class name of the ATC code the coder assigned for
  this record's indication; blank when the verbatim is not yet coded.
- `CMCLASCD` is the code of that class; blank when the verbatim is
  not yet coded.

**Note:** one drug can carry several ATC codes. The sponsor's coding
convention codes each record to the one ATC code that fits the indication
reported with it, so the same drug record can code to a different `CMCLAS`
on different records, and no record is coded to several classes or carries
`MULTIPLE` as its class.
