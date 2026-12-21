# Write a number as text with up to two decimal places

**Goal:** write each analysis value (`AVAL`) as display text, `AVALC`,
keeping at most two decimal places and no trailing zeros.

**Input:** one numeric analysis value per subject: whole numbers, values
with fewer and with more than two decimal places, values stored a hair
below a half, and a value that was not collected.

**Variables:**

- `AVAL`: the analysis value as collected; empty when it was not
  collected.
- `AVALC`: the analysis value rounded to two decimal places and written
  without trailing zeros, so 85 shows as 85, 85.5 as 85.5 and 85.25 as
  85.25, with no decimal point left for a whole number; blank when the
  value was not collected.

**Note:** the rounding is the one the file-level display precision uses:
a half goes away from zero, and so does a value stored a hair below a
half, so 1.005 shows as 1.01 and -1.005 as -1.01. Only zeros after the
last kept decimal digit are dropped: 100 stays 100 and 0.05 stays 0.05,
while 4.096 rounds to 4.10 and shows as 4.1, and 1.995 rounds to 2. A
zero the collected value was written with, as in 12.30, is not kept,
and a value that rounds to zero shows as 0, without a minus sign.
