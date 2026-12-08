# MedDRA Hierarchy from Coder-Assigned LLT Codes

**Goal:** derive one AE record per collected event, retaining the reported
term and carrying the full coded MedDRA hierarchy from the LLT code assigned
by a medical coder.

**Input:** event records with `AETERM` and a coder-assigned `AELLTCD`, plus a
small MedDRA-shaped extract with one row per LLT-to-SOC path. Its LLT, PT,
HLT, and HLGT names and all codes are invented; this is not an official
MedDRA release.

**Variables:**

- `AETERM` is the event text as reported, even when it differs from the
  selected lowest-level term.
- `AELLT` is the dictionary name of the code in `AELLTCD`.
- `AELLTCD` is the coder-assigned lowest-level term code.
- `AEDECOD` is the preferred-term name.
- `AEPTCD` is the preferred-term code.
- `AEHLT` is the high-level term name.
- `AEHLTCD` is the high-level term code.
- `AEHLGT` is the high-level group term name.
- `AEHLGTCD` is the high-level group term code.
- `AEBODSYS` is the primary SOC name.
- `AEBODSCD` is the primary SOC code.
- `AESOC` repeats the primary SOC name in `AEBODSYS`.
- `AESOCCD` repeats the primary SOC code in `AEBODSCD`.

**Note:** the first two coded LLTs share a PT with primary and secondary SOC
paths. The paths also have different HLT and HLGT values, so every hierarchy
field must come from the primary path. Each secondary row appears first in
the extract. An unknown or absent LLT code leaves the derived hierarchy
blank; an unknown assigned code remains visible in `AELLTCD` for review.
