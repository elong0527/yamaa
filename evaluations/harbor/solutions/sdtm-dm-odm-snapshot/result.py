# Reference solution for the yamaa benchmark sdtm-dm-odm-snapshot (Python
# track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

"""Build the SDTM DM dataset from the EDC's ODM snapshot, one row per item.

One record per subject, with columns:
STUDYID, DOMAIN, USUBJID, SUBJID, BRTHDTC, AGE, AGEU, SEX
"""

import csv

INPUT_PATH = "/app/input/odm.csv"
OUTPUT_PATH = "/app/output/dm.csv"

COLUMNS = ["STUDYID", "DOMAIN", "USUBJID", "SUBJID", "BRTHDTC", "AGE", "AGEU", "SEX"]


def main():
    # Each subject's item values by OID, subjects in the order they appear. An
    # item recorded without a value is an empty text.
    subjects = {}
    with open(INPUT_PATH, newline="", encoding="utf-8") as fh:
        for row in csv.DictReader(fh):
            values = subjects.setdefault((row["StudyOID"], row["SubjectKey"]), {})
            values[row["ItemOID"]] = row["Value"]
    rows = []
    for (study, key), values in subjects.items():
        age = values.get("IT.DM.AGE", "")
        rows.append(
            {
                "STUDYID": study,
                "DOMAIN": "DM",
                "USUBJID": f"{study}-{key}",
                "SUBJID": key,
                "BRTHDTC": values.get("IT.DM.BRTHDAT", ""),
                "AGE": age,
                "AGEU": "YEARS" if age else "",
                "SEX": values.get("IT.DM.SEX", ""),
            }
        )
    with open(OUTPUT_PATH, "w", newline="", encoding="utf-8") as fh:
        writer = csv.DictWriter(fh, fieldnames=COLUMNS)
        writer.writeheader()
        writer.writerows(rows)


if __name__ == "__main__":
    main()
