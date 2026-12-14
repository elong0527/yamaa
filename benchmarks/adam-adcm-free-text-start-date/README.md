# Free-Text Start Dates Read as ISO 8601 Dates

**Goal:** one row per concomitant medication with its analysis start as
ISO 8601 text (`ASTDTC`), as a date (`ASTDT`) and with a flag (`ASTDTF`)
marking a supplied day, read from a start the sites recorded as free text
in several spellings.

**Input:** raw concomitant medication records as the sites entered them on
the case report form, before mapping to the SDTM CM domain, each identified
by its sequence number (`CMSEQ`), carrying the reported name (`CMTRT`) and
the collected start (`CMSTDAT`) as the site wrote it, not yet converted to
the ISO 8601 text SDTM keeps in `CMSTDTC`.

**Variables:**

- `ASTDTC` is the start as ISO 8601 text at the precision it was collected:
  `2001-03-04` for a full date and `2001-03` for a month alone. It is empty
  when no start was collected.
- `ASTDT` is the analysis start date: the collected date, or the first day
  of the month when only a month was collected. It is empty when no start
  was collected.
- `ASTDTF` is `D` when only a month was collected, so the day of `ASTDT`
  was supplied. It is empty when the full date was collected and when no
  start was collected.

**Note:** five spellings of the start are accepted: an ISO 8601 date such as
`2001-03-04`; a two-digit day, three-letter month and four-digit year such
as `04MAR2001`, the month in any letter case; a slashed date such as
`03/04/2001`, which reads month first; eight digits such as `20010304`; and
a three-letter month and year such as `MAR2001`. A start written in any
other spelling stops the run rather than being guessed.
