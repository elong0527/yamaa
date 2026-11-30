# Combine Three Subject Sources, Keeping Subjects Any One of Them Holds

**Goal:** give one row for each subject that the demographics, the
questionnaire or the laboratory results hold, with the subject's age
(`AGE`), questionnaire score (`QSSCORE`) and laboratory result (`LBSTRESN`)
side by side.

**Input:** one `spec.yaml` over three sources of one record per subject: the
demographics with the age, the questionnaire with the total score, and the
laboratory results with one result in standard units.

**Variables:**

- `AGE`: the subject's age from the demographics; missing when the
  demographics hold no record for the subject, or hold one without an age.
- `QSSCORE`: the subject's questionnaire total score; missing when the
  questionnaire holds no record for the subject.
- `LBSTRESN`: the subject's laboratory result in standard units; missing when
  the laboratory results hold no record for the subject.

**Note:** a subject appears once whichever sources hold it, all three, any
two or only one, so no subject is lost because one source is missing it. A
subject whose demographics record lacks an age still counts as held by the
demographics and is not repeated. The rows are in subject order, whatever
order the sources store them in, so the result does not depend on which
source is read first.
