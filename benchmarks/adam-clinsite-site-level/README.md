# Clinical Site Data at Site Level

**Goal:** build one record per clinical site and treatment arm for a
Bioresearch Monitoring (BIMO) submission, with the site identifier
(`SITEID`), the treatment arm (`ARM`), the number of treated subjects
(`SAFPOP`), and the number of enrolled subjects (`ENRLPOP`) in that arm
at that site.

**Input:** one row per subject carrying the study identifier, the unique
subject identifier, the site key, the subject's treatment arm, and the
treated flag.

**Variables:**

- `SITEID` is the site key exactly as collected, leading zeros kept, so a
  site key of `007` and a site key of `7` are different sites.
- `ARM` is the treatment arm the subjects of the record were assigned to,
  treated or not.
- `SAFPOP` is the number of treated subjects in the arm at the site; it is
  zero for an arm whose subjects at the site were all untreated.
- `ENRLPOP` is the number of enrolled subjects in the arm at the site,
  treated or not.

**Note:** a site and arm appear in the dataset exactly when at least one
subject row names both. A site with subjects in two arms gets two records,
one for each arm. An arm with only untreated subjects at a site still gets
a record, with a treated count of zero, while a site named by no subject
row gets no record at all.
