# Weight Used for Dosing

**Goal:** derive, at each treatment cycle, the weight used for dosing
(`DOSEWT`) and the body surface area from it (`BSA`) as parameters of
their own, beside the collected weight (`WEIGHT`).

**Input:** SDTM vital-signs weights, with visit dates and sequence numbers,
plus subject-level baseline height in centimetres.

**Variables:**

- `PARAMCD` and `PARAM` name the parameter: `WEIGHT` (`Weight (kg)`),
  `DOSEWT` (`Weight Used for Dosing (kg)`) or `BSA` (`Body Surface Area
  for Dosing (m^2)`). Each cycle has one record of each.
- `AVISITN` is the treatment cycle number.
- `ADT` is the collection date, absent when no date was collected.
- `AVAL` holds the parameter's value. For `WEIGHT` it is the collected
  weight in kilograms, absent for a missing measurement.
  For `DOSEWT` it starts with the first observed weight. A change of at
  least 10%, upwards or downwards from the retained weight, replaces it
  with the current weight. Smaller changes and missing measurements keep
  the prior retained weight. The replacement applies on the triggering
  cycle too. There is no retained weight until a weight has been
  observed. For `BSA` it is the square root of the weight used for
  dosing times baseline height divided by 3600, in square metres, absent
  when either is unavailable. Values are displayed to two decimal places.

The published cycle pattern follows Table 3 of Liu et al.,
[PharmaSUG 2020 DS-235][1].
Additional invented measurements exercise repeated exact-boundary resets,
missing weight and independent subjects.

[1]: https://pharmasug.org/proceedings/2020/DS/PharmaSUG-2020-DS-235.pdf
