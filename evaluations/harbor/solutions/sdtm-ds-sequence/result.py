# Reference solution for the yamaa benchmark sdtm-ds-sequence (Python track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

"""Build the SDTM DS dataset from the collected DS_RAW dataset.

One output record per collected disposition record. DSDTC keeps the
collection date exactly as collected, a partial date included. DSSEQ
numbers each subject's records from 1 in the time order of their
collection dates, earliest first; ISO 8601 text sorts in that order.
"""

import csv

INPUT_PATH = "/app/input/ds_raw.csv"
OUTPUT_PATH = "/app/output/ds.csv"

MILESTONES = {"INFORMED CONSENT OBTAINED", "RANDOMIZED"}


def main():
    with open(INPUT_PATH, newline="", encoding="utf-8") as handle:
        rows = list(csv.DictReader(handle))

    records = []
    for row in rows:
        outcome = row["DSDECOD"]
        records.append(
            {
                "STUDYID": row["STUDY"],
                "DOMAIN": "DS",
                "USUBJID": row["PATNUM"],
                "DSDECOD": outcome,
                "DSCAT": (
                    "PROTOCOL MILESTONE"
                    if outcome in MILESTONES
                    else "DISPOSITION EVENT"
                ),
                "DSDTC": row["DSDTCOL"],
            }
        )

    # A record with no date comes after the subject's dated records.
    records.sort(
        key=lambda r: (r["STUDYID"], r["USUBJID"], r["DSDTC"] == "", r["DSDTC"])
    )
    counts = {}
    for record in records:
        subject = (record["STUDYID"], record["USUBJID"])
        counts[subject] = counts.get(subject, 0) + 1
        record["DSSEQ"] = counts[subject]

    fieldnames = [
        "STUDYID",
        "DOMAIN",
        "USUBJID",
        "DSSEQ",
        "DSDECOD",
        "DSCAT",
        "DSDTC",
    ]
    with open(OUTPUT_PATH, "w", newline="", encoding="utf-8") as handle:
        writer = csv.DictWriter(handle, fieldnames=fieldnames)
        writer.writeheader()
        for record in records:
            writer.writerow({name: record[name] for name in fieldnames})


if __name__ == "__main__":
    main()
