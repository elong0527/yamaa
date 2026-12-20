# Planned Time Points Around Dosing

**Goal:** carry each collected vital-signs result with its actual
collection datetime, and add the planned time point it was
scheduled for and the dose it is timed from: `VSTESTCD`,
`VSTEST`, `VSORRES`, `VSSTRESC`, `VSDTC`, `VSDY`, `VSTPT`,
`VSTPTNUM`, `VSELTM`, `VSTPTREF`, and `VSRFTDTC`.

**Input:** long-form Operational Data Model (ODM) data with one row
per collected item, carrying the collection form (`FormOID`), the
item (`ItemOID`), and the stored value (`Value`); a small test
dictionary (`vs_mapping.csv`) translating each vital-signs item
into its test short name, test name, and unit; plus
demographics rows carrying the reference start date. Each planned
time point arrives as its own vital-signs form, so the form tells
which scheduled reading a result belongs to. The first-dose
datetime rides along on the dosing form `FO.EX`.

**Variables:**

- `VSSEQ` numbers the records per subject in schedule order, then
  pulse, systolic, and diastolic blood pressure within each time
  point.
- `VSTESTCD` is the test short name, looked up from the test
  dictionary by item: `PULSE`, `SYSBP`, or `DIABP`. Items with no
  dictionary entry (the datetime and dosing items) give no record.
- `VSTEST` is the test name from the test dictionary: `Pulse Rate`,
  `Systolic Blood Pressure`, or `Diastolic Blood Pressure`.
- `VSORRES` is the result in original units, the value on the
  test's item row within the form.
- `VSORRESU` is the original unit from the test dictionary:
  `beats/min` or `mmHg`.
- `VSSTRESC` is the result in standard format as text; pulse and
  blood pressure were collected in standard units, so it is the
  original result written as a number (`72`).
- `VSSTRESN` is the same standard result as a number.
- `VSSTRESU` is the standard unit, carried from the original
  unit.
- `VSDTC` is the actual collection datetime from the form's
  datetime item row, shared by every result on that form; a form
  with no datetime item stops the run.
- `VSDY` is the study day of the collection datetime, counted
  from the subject's reference start date: that date is day 1,
  there is no day zero, and dates before it count back from -1;
  missing when the subject has no reference start date.
- `VSTPT` is the planned time point name for the collection
  form: `PRE-DOSE`, `30 MIN POST-DOSE`, `1 H POST-DOSE`, or
  `4 H POST-DOSE`.
- `VSTPTNUM` is the planned time point number for the form:
  1 through 4 in schedule order.
- `VSELTM` is the planned elapsed time since the first dose for
  the form, in ISO 8601 duration form: `-PT15M` before the dose,
  then `PT30M`, `PT1H`, and `PT4H` after it.
- `VSTPTREF` names the reference time point the planned elapsed
  time counts from: `FIRST DOSE` on every record.
- `VSRFTDTC` is the date and time of that reference time point,
  the first-dose datetime from the subject's dosing form.

**Note:** the planned elapsed time stays in duration form next to
the actual collection datetime, so a reading taken later than
planned keeps its late actual datetime and the gap shows when the
two are compared. Each reading is also checked against the
first-dose datetime in `VSRFTDTC`: a post-dose reading dated before
the dose, or a pre-dose reading dated after it, stops the run.
