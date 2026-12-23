# Reference solution for the yamaa benchmark adam-advs-first-observed-carry (Python track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

"""Build ADVS from VS and ADSL: the first visit with a collected result on
or before the first dose is the baseline record (ABLFL "Y"), and its result
is BASE on every record of the subject and parameter."""

import csv
import os

INPUT_DIR = "/app/input"
OUTPUT_DIR = "/app/output"
PARAMS = {
    "SYSBP": "Systolic Blood Pressure (mmHg)",
    "DIABP": "Diastolic Blood Pressure (mmHg)",
}
FIELDNAMES = [
    "STUDYID",
    "USUBJID",
    "PARAMCD",
    "PARAM",
    "AVISITN",
    "ADT",
    "TRTSDT",
    "AVAL",
    "ABLFL",
    "BASE",
]


def read(name):
    with open(os.path.join(INPUT_DIR, name), newline="") as f:
        return list(csv.DictReader(f))


def main():
    rows = read("vs.csv")
    trtsdt = {row["USUBJID"]: row["TRTSDT"] for row in read("adsl.csv")}

    # For each subject and parameter, find the first visit (by visit
    # number) with a collected result dated on or before the first dose.
    # ISO dates compare as text.
    first = {}
    for row in rows:
        start = trtsdt.get(row["USUBJID"], "")
        if row["AVAL"] == "" or not row["ADT"] or not start or row["ADT"] > start:
            continue
        key = (row["USUBJID"], row["PARAMCD"])
        visit = int(row["AVISITN"])
        if key not in first or visit < first[key][0]:
            first[key] = (visit, row["AVAL"])

    out_rows = []
    for row in sorted(
        rows, key=lambda r: (r["USUBJID"], r["PARAMCD"], int(r["AVISITN"]))
    ):
        key = (row["USUBJID"], row["PARAMCD"])
        base = first[key][1] if key in first else ""
        ablfl = (
            "Y"
            if key in first
            and row["AVAL"] != ""
            and int(row["AVISITN"]) == first[key][0]
            else ""
        )
        out_rows.append(
            {
                "STUDYID": row["STUDYID"],
                "USUBJID": row["USUBJID"],
                "PARAMCD": row["PARAMCD"],
                "PARAM": PARAMS.get(row["PARAMCD"], ""),
                "AVISITN": row["AVISITN"],
                "ADT": row["ADT"],
                "TRTSDT": trtsdt.get(row["USUBJID"], ""),
                "AVAL": row["AVAL"],
                "ABLFL": ablfl,
                "BASE": base,
            }
        )

    os.makedirs(OUTPUT_DIR, exist_ok=True)
    with open(os.path.join(OUTPUT_DIR, "advs.csv"), "w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=FIELDNAMES)
        writer.writeheader()
        writer.writerows(out_rows)


if __name__ == "__main__":
    main()
