Following CDISC SDTM standards, use the provided MORPHOLOGY dataset to create
an MO dataset with one record per cell type finding per subject.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, USUBJID, MOSEQ, MOTESTCD, MOTEST, MOORRES, MOSTRESC, MODTC

Use SDTMIG 3.3. DOMAIN is "MO". MOSEQ is the finding identifier supplied
by SEQ within each subject. MOTESTCD is "CELLTYPE" and MOTEST is "Cell Type".
MOORRES is the collected RESULT, and MODTC is the collection DATE.
MOSTRESC is "SMALL CELL" for a RESULT of "small cell" and "NON-SMALL CELL"
for a RESULT of "non-small cell".

Read the source datasets from /app/input and save the completed dataset as
/app/output/mo.csv.
