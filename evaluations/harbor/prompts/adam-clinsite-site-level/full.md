Following CDISC ADaM standards, use the provided ADSL dataset to create a
CLINSITE dataset with one record per clinical site and treatment arm.

The output dataset should contain the following columns in this order:
STUDYID, SITEID, ARM, SAFPOP, ENRLPOP

A subject counts as treated when its treated flag, SAFFL, is "Y".
A site and arm appear in the dataset exactly when at least one subject
row names both, so a site with subjects in two arms has two records, and
a site named by no subject row does not appear.
SITEID is the site key exactly as collected, leading zeros kept, so a
site key of "007" and a site key of "7" are different sites.
ARM is the treatment arm the subjects of the record were assigned to,
treated or not.
SAFPOP is the number of treated subjects in the arm at the site, and it
is zero for an arm whose subjects at the site were all untreated.
ENRLPOP is the number of enrolled subjects in the arm at the site,
treated or not.

Read the source datasets from /app/input and save the completed dataset as
/app/output/clinsite.csv.
