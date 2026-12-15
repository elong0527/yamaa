# Carry Each Event's Severity

**Goal:** one Analysis Dataset for Adverse Events (ADAE) row per
collected adverse event (AE), carrying `AEDECOD` and `AESEV`.

**Input:** collected adverse events with their coded terms, plus a
working extract of the severity recorded for each event, keyed by the
study, the subject and the event's sequence number. The extract is not
an SDTM dataset: SDTM keeps the severity on the event record itself,
and the extract isolates it so that it must be matched to its event.

**Variables:**

- `AEDECOD` is the dictionary-derived term collected for the event;
  always present from the collected record.
- `AESEV` is the severity/intensity recorded for that event; empty
  when the event has no severity record, or the record carries no
  severity.

**Note:** severity is matched on the study and subject identifiers
together with the event sequence number, so two events for one subject
keep their own severities apart. A severity record for an event that
was never collected is ignored: it creates no row.
