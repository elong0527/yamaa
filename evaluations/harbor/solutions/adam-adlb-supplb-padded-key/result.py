# Reference solution for the yamaa benchmark adam-adlb-supplb-padded-key (Python track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

import csv

INPUT_DIR = "/app/input"
OUTPUT_DIR = "/app/output"

COLUMNS = ["STUDYID", "USUBJID", "LBSEQ", "PARAMCD", "AVAL", "LBCLSIG", "LBCOMM"]
QUALIFIERS = ("LBCLSIG", "LBCOMM")


def main():
    with open(f"{INPUT_DIR}/lb.csv", newline="") as f:
        lb_rows = list(csv.DictReader(f))
    with open(f"{INPUT_DIR}/supplb.csv", newline="") as f:
        supp_rows = list(csv.DictReader(f))

    # Each laboratory record's qualifiers by name. IDVARVAL is the LBSEQ as
    # text, sometimes padded with leading blanks, so it is read as a number.
    qualifiers = {}
    for row in supp_rows:
        if row["RDOMAIN"] != "LB" or row["IDVAR"] != "LBSEQ":
            continue
        key = (row["STUDYID"], row["USUBJID"], int(row["IDVARVAL"].strip()))
        names = qualifiers.setdefault(key, {})
        if row["QNAM"] in names:
            raise ValueError(f"{key}: {row['QNAM']} given twice")
        names[row["QNAM"]] = row["QVAL"]

    out_rows = []
    for row in lb_rows:
        key = (row["STUDYID"], row["USUBJID"], int(row["LBSEQ"]))
        names = qualifiers.get(key, {})
        out = {
            "STUDYID": row["STUDYID"],
            "USUBJID": row["USUBJID"],
            "LBSEQ": row["LBSEQ"],
            "PARAMCD": row["LBTESTCD"],
            "AVAL": row["LBSTRESN"],
        }
        for name in QUALIFIERS:
            out[name] = names.get(name, "")
        out_rows.append(out)

    with open(f"{OUTPUT_DIR}/adlb.csv", "w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=COLUMNS)
        writer.writeheader()
        writer.writerows(out_rows)


if __name__ == "__main__":
    main()
