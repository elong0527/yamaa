# Reject a Severity Looked Up by a Numeric Grade

**Goal:** derive the severity (`AESEV`) of each adverse event from its
collected toxicity grade.

**Input:** adverse events with the reported term and the toxicity grade, a
whole number.

**Variables:**

- `DOMAIN` would be `AE` on every record.
- `AETERM` would be the event as reported.
- `AESEV` would be `MILD` for grade 1, `MODERATE` for grade 2 and `SEVERE`
  for grade 3.

**Note:** the grades of the lookup are written as text, while the collected
grade is a number, and a number never equals text, so no grade could be
looked up. The request is rejected before any record is read and no artifact
is accepted.

## How to fix

Derive the grade as text in a column left out of `output.columns`, and look
that column up:

```yaml
- name: TOXGRC
  type: str
  label: Toxicity Grade as Text
  derivation: AE_RAW.TOXGR

- name: AESEV
  type: str
  label: Severity/Intensity
  derivation:
    mapping:
      source: TOXGRC
      dict: {"1": MILD, "2": MODERATE, "3": SEVERE}
```

When other specifications read the same grades, declare them once in the
project file and read the number itself with `decode`:

```yaml
codelists:
  - id: TOXGR
    name: Toxicity Grade
    data_type: integer
    items:
      - {value: 1, decode: MILD}
      - {value: 2, decode: MODERATE}
      - {value: 3, decode: SEVERE}
```

```yaml
derivation:
  decode: {source: AE_RAW.TOXGR, codelist: TOXGR}
```

Do not remove the grade from the input's `types` to make it text: every other
use of the grade would then read text as well.
