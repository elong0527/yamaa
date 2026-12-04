# Reference solution for the yamaa benchmark adam-advs-locf (Python track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

"""Create the ADVS dataset from the VS dataset.

Every collected record is kept, with AVAL as collected (missing when
nothing was collected). A visit with no collected value also gets an LOCF
record (DTYPE "LOCF") whose AVAL is the value from the closest earlier
visit, in visit-number order, that has one, for the same subject and
parameter. A visit with no earlier value gets no LOCF record. A collected
value of zero is carried like any other value. ASEQ numbers each
subject's records by PARAMCD, then AVISITN, the collected record before
the LOCF record of the same visit.
"""

import csv

INPUT_PATH = "/app/input/vs.csv"
OUTPUT_PATH = "/app/output/advs.csv"

PARAMS = {
    "SYSBP": "Systolic Blood Pressure (mmHg)",
    "DIABP": "Diastolic Blood Pressure (mmHg)",
}
COLUMNS = ["USUBJID", "ASEQ", "PARAMCD", "PARAM", "AVISITN", "AVAL", "DTYPE"]


def main() -> None:
    with open(INPUT_PATH, newline="") as f:
        rows = list(csv.DictReader(f))

    rows.sort(key=lambda r: (r["USUBJID"], r["PARAMCD"], int(r["AVISITN"])))
    records = []
    last_value = {}
    for row in rows:
        key = (row["USUBJID"], row["PARAMCD"])
        base = {
            "USUBJID": row["USUBJID"],
            "PARAMCD": row["PARAMCD"],
            "PARAM": PARAMS.get(row["PARAMCD"], ""),
            "AVISITN": row["AVISITN"],
        }
        collected = row["AVALCOL"]
        records.append({**base, "AVAL": collected, "DTYPE": ""})
        if collected != "":
            last_value[key] = collected
        elif key in last_value:
            records.append({**base, "AVAL": last_value[key], "DTYPE": "LOCF"})

    counters = {}
    for record in records:
        counters[record["USUBJID"]] = counters.get(record["USUBJID"], 0) + 1
        record["ASEQ"] = counters[record["USUBJID"]]

    with open(OUTPUT_PATH, "w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=COLUMNS)
        writer.writeheader()
        writer.writerows(records)


if __name__ == "__main__":
    main()
