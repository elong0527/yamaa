# Adverse Event Incidence Results

**Goal:** emit long-format adverse event incidence results, retaining the
analysis definition with every value in an Analysis Results Standard (ARS)
style dataset.

**Input:** subject analysis records with planned treatment, treatment code
and safety flag, and adverse event analysis records with emergence flag.

**Variables:**

The subject-level file, `subjects.csv`, holds one record per safety
subject:

- `TRT01P` is the planned treatment name.
- `TRT01PN` is the planned treatment code.
- `EVENTN` is 1 when the subject has a treatment-emergent adverse event and
  0 otherwise.

The results file, `results.csv`:

- `ANALYSISID` is AEINC.
- `ANALYSISSETID` is SAFETY.
- `DATASET` is ADAE.
- `VARIABLE` is USUBJID.
- `ANALYSISSET` is SAFFL = 'Y', limiting the numerator and denominator to
  safety subjects.
- `DATASUBSET` is TRTEMFL = 'Y', limiting qualifying events to
  treatment-emergent events.
- `GROUPINGID` is TRT01P.
- `GROUPORDER` is the planned treatment code from subject analysis records.
- `GROUPLEVEL` is the planned treatment name from subject analysis records.
- `METHODID` is AEINCIDENCE.
- `OPERATIONID` is COUNT or PERCENT.
- `RESULT` is the number of safety subjects with at least one
  treatment-emergent adverse event, or that number as a percentage of all
  safety subjects in the treatment group. Neither result is rounded.

**Note:** repeated qualifying events count once per subject. A safety
treatment group without qualifying events retains both result rows at 0;
a group without safety subjects has no result rows. This flat results
dataset illustrates ARS analysis-to-result linkage, not an ARS document.
