# Reference solution for the yamaa benchmark adam-adpp-period-treatment (Python track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

import csv
import os
from datetime import datetime

INPUT_DIR = "/app/input"
OUTPUT_DIR = "/app/output"

OUT_FIELDS = [
    "STUDYID", "USUBJID", "PARCAT1", "PARAMCD", "PARAM", "PPRFTDTC",
    "APERIOD", "TRTA", "DOSEA", "DOSEU", "AVAL", "AVALU",
]


def read(name):
    with open(os.path.join(INPUT_DIR, name), newline="") as f:
        return list(csv.DictReader(f))


def main():
    adsl = {(r["STUDYID"], r["USUBJID"]): r for r in read("adsl.csv")}
    # Each subject's doses by their exact start date and time.
    doses = {(r["STUDYID"], r["USUBJID"], r["EXSTDTC"]): r for r in read("ex.csv")}

    out_rows = []
    for pp in read("pp.csv"):
        subject = adsl[(pp["STUDYID"], pp["USUBJID"])]
        reference = datetime.fromisoformat(pp["PPRFTDTC"])
        aperiod = trta = ""
        # The ADSL period whose start and end, both included, hold the time.
        for number in (1, 2):
            start = datetime.fromisoformat(subject[f"AP0{number}SDTM"])
            end = datetime.fromisoformat(subject[f"AP0{number}EDTM"])
            if start <= reference <= end:
                aperiod, trta = str(number), subject[f"TRT0{number}A"]
                break
        ex = doses.get((pp["STUDYID"], pp["USUBJID"], pp["PPRFTDTC"]))
        out_rows.append({
            "STUDYID": pp["STUDYID"],
            "USUBJID": pp["USUBJID"],
            "PARCAT1": pp["PPCAT"],
            "PARAMCD": pp["PPTESTCD"],
            "PARAM": pp["PPTEST"],
            "PPRFTDTC": pp["PPRFTDTC"],
            "APERIOD": aperiod,
            "TRTA": trta,
            "DOSEA": ex["EXDOSE"] if ex else "",
            "DOSEU": ex["EXDOSU"] if ex else "",
            "AVAL": pp["PPSTRESN"],
            "AVALU": pp["PPSTRESU"],
        })

    os.makedirs(OUTPUT_DIR, exist_ok=True)
    with open(os.path.join(OUTPUT_DIR, "adpp.csv"), "w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=OUT_FIELDS)
        writer.writeheader()
        writer.writerows(out_rows)


if __name__ == "__main__":
    main()
