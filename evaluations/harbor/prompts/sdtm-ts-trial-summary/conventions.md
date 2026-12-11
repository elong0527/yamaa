Following CDISC SDTM standards, use the provided PROTOCOL dataset to create a
TS dataset with one record per protocol parameter per study.

The output dataset should contain the following columns in this order:
STUDYID, DOMAIN, TSSEQ, TSPARMCD, TSPARM, TSVAL, TSVALCD, TSVCDREF

DOMAIN is "TS". TSSEQ is 1 to 8 in this order of TSPARMCD and TSPARM:
"TITLE" and "Trial Title", "TPHASE" and "Trial Phase Classification",
"RANDOM" and "Trial is Randomized", "PLANSUB" and "Planned Number of
Subjects", "TBLIND" and its CDISC name, "SPONSOR" and "Clinical Study
Sponsor", "SSTDTC" and "Study Start Date", and "SENDTC" and "Study End Date".
TSVALCD is "C15601" for "PHASE II TRIAL", "C49488" for "Y", "C15228" for
"DOUBLE BLIND", SponsorDUNS for the sponsor, or has no value. TSVCDREF is
"CDISC", "DUNS", "ISO 8601" or has no value.
For planned enrollment, TSVAL is integer text with no decimal point.

Read the source datasets from /app/input and save the completed dataset as
/app/output/ts.csv.
