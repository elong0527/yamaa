# Reference solution for the yamaa benchmark adam-clinsite-site-level (Python track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

"""Build CLINSITE (one record per clinical site and arm) from ADSL.

Reads /app/input/adsl.csv and writes /app/output/clinsite.csv with
columns STUDYID, SITEID, ARM, SAFPOP, ENRLPOP.

Rules:
- A subject counts as treated when SAFFL is "Y".
- A site and arm appear exactly when at least one subject row names both.
- SITEID is the site key exactly as collected (SITENUM); leading zeros
  are kept, so "007" and "7" are different sites.
- ARM is the treatment arm the subjects were assigned to, treated or not.
- SAFPOP is the number of treated subjects in the arm at the site (0 when
  none).
- ENRLPOP is the number of enrolled subjects in the arm at the site.
"""

import csv
import os
from collections import OrderedDict

INPUT_DIR = "/app/input"
OUTPUT_DIR = "/app/output"


def main():
    with open(os.path.join(INPUT_DIR, "adsl.csv"), newline="") as f:
        rows = list(csv.DictReader(f))

    records = OrderedDict()
    for row in rows:
        key = (row["STUDYID"], row["SITENUM"], row["ARM"])
        entry = records.setdefault(key, {"safpop": 0, "enrlpop": 0})
        entry["enrlpop"] += 1
        if row["SAFFL"] == "Y":
            entry["safpop"] += 1

    out_rows = []
    for (studyid, site, arm), entry in sorted(records.items()):
        out_rows.append(
            {
                "STUDYID": studyid,
                "SITEID": site,
                "ARM": arm,
                "SAFPOP": entry["safpop"],
                "ENRLPOP": entry["enrlpop"],
            }
        )

    os.makedirs(OUTPUT_DIR, exist_ok=True)
    with open(os.path.join(OUTPUT_DIR, "clinsite.csv"), "w", newline="") as f:
        writer = csv.DictWriter(
            f, fieldnames=["STUDYID", "SITEID", "ARM", "SAFPOP", "ENRLPOP"]
        )
        writer.writeheader()
        writer.writerows(out_rows)


if __name__ == "__main__":
    main()
