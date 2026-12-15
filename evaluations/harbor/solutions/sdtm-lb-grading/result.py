# Reference solution for the yamaa benchmark sdtm-lb-grading (Python track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

"""Build the SDTM LB dataset from LB_RAW.

One record per collected neutrophil (ANC) or hemoglobin (HGB) result,
with LBTOXGR the CTCAE v5.0 toxicity grade for the test. The fixed
bands come first; grade 1 then runs up to below the record's lower
limit of normal (LBSTNRLO), and a result at or above it is grade 0.
Each band includes its lower limit and excludes its upper one.
Results for any other test get no record.
"""

import csv
import os

INPUT_DIR = "/app/input"
OUTPUT_DIR = "/app/output"

# (upper limit exclusive, grade) pairs in ascending order: a value takes
# the grade of the first band whose upper limit it is below.
FIXED_BANDS = {
    "ANC": [(0.5, "4"), (1.0, "3"), (1.5, "2")],
    "HGB": [(8.0, "3"), (10.0, "2")],
}


def grade(value, bands, lower_normal):
    for upper, band_grade in bands:
        if value < upper:
            return band_grade
    if lower_normal is None:
        return None
    return "1" if value < lower_normal else "0"


def number(text):
    text = (text or "").strip()
    return float(text) if text else None


def main():
    with open(os.path.join(INPUT_DIR, "lb_raw.csv"), newline="") as f:
        rows = list(csv.DictReader(f))

    out = []
    for row in rows:
        test = row["LBTESTCD"]
        bands = FIXED_BANDS.get(test)
        if bands is None:
            continue
        value = number(row["LBSTRESN"])
        lower_normal = number(row["LBSTNRLO"])
        toxgr = None if value is None else grade(value, bands, lower_normal)
        out.append(
            {
                "DOMAIN": "LB",
                "STUDYID": row["STUDYID"],
                "USUBJID": row["USUBJID"],
                "LBSEQ": row["LBSEQ"],
                "LBTESTCD": test,
                "LBSTRESN": row["LBSTRESN"],
                "LBSTNRLO": row["LBSTNRLO"],
                "LBTOXGR": toxgr,
            }
        )
    out.sort(key=lambda r: (r["STUDYID"], r["USUBJID"], int(r["LBSEQ"])))

    os.makedirs(OUTPUT_DIR, exist_ok=True)
    columns = [
        "STUDYID",
        "DOMAIN",
        "USUBJID",
        "LBSEQ",
        "LBTESTCD",
        "LBSTRESN",
        "LBSTNRLO",
        "LBTOXGR",
    ]
    with open(os.path.join(OUTPUT_DIR, "lb.csv"), "w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=columns)
        writer.writeheader()
        writer.writerows(out)


if __name__ == "__main__":
    main()
