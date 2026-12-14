# Text Cleanup

**Goal:** standardize the free text a site enters for each adverse event
(the reported term and the causality) and pull the reference number out of
the sponsor's identifier.

**Input:** the site's AE records (`input/ae.csv`) carrying the collected
`AESPID`, `AETERM`, and `AEREL`.

**Variables:**

- `AEREFNUM` is the number taken from `AESPID` values shaped like `AE-001`;
  a missing identifier leaves it missing and any other shape gives `-1`.
- `AETERMLO` is the reported term in lower case.
- `AERELLC` is the causality in lower case; a missing causality gives `not
  reported`.
- `AREL` is the analysis causality in upper case: `RELATED`, `POSSIBLY
  RELATED`, `NOT RELATED`, or `NOT REPORTED`.

**Note:** the identifier pattern accepts exactly three digits, so `AE-000`
gives `0`, which a missing identifier never does, while `AE-1000` and a
lowercase `ae-007` each give `-1`.

**Purpose:** the input holds the terms and causality as the sites entered
them, before the SDTM conversion that SDTMIG recommends, which writes text
in upper case. The output is a working dataset for text processing ahead
of the tables: a submitted ADAE keeps `AETERM` as SDTM delivers it, and the
lower-case copies `AETERMLO` and `AERELLC` serve the grouping that the
tables need.
