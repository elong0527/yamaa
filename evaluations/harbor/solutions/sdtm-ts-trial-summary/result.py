import csv
from decimal import Decimal
from pathlib import Path

input_dir = Path("/app/input")
output_dir = Path("/app/output")
output_dir.mkdir(exist_ok=True)
columns = [
    "STUDYID",
    "DOMAIN",
    "TSSEQ",
    "TSPARMCD",
    "TSPARM",
    "TSVAL",
    "TSVALCD",
    "TSVCDREF",
]
with (input_dir / "protocol.csv").open(newline="", encoding="utf-8-sig") as source:
    protocols = list(csv.DictReader(source))
rows = []
for protocol in protocols:
    study = protocol["Study"]
    phase_value, phase_code = {"Phase 2": ("PHASE II TRIAL", "C15601")}[
        protocol["Phase"]
    ]
    random_value, random_code = {"Yes": ("Y", "C49488")}[protocol["Randomized"]]
    blind_value, blind_code = {"Double-blind": ("DOUBLE BLIND", "C15228")}[
        protocol["Blinding"]
    ]
    planned = Decimal(protocol["PlannedSubjects"])
    if planned != planned.to_integral_value():
        raise ValueError("PlannedSubjects must be an integer")
    parameters = [
        (1, "TITLE", "Trial Title", protocol["Title"], "", ""),
        (2, "TPHASE", "Trial Phase Classification", phase_value, phase_code, "CDISC"),
        (3, "RANDOM", "Trial is Randomized", random_value, random_code, "CDISC"),
        (4, "PLANSUB", "Planned Number of Subjects", str(int(planned)), "", ""),
        (5, "TBLIND", "Trial Blinding Schema", blind_value, blind_code, "CDISC"),
        (6, "SPONSOR", "Clinical Study Sponsor", protocol["Sponsor"],
         protocol["SponsorDUNS"], "DUNS"),
        (7, "SSTDTC", "Study Start Date", protocol["StudyStart"], "", "ISO 8601"),
        (8, "SENDTC", "Study End Date", protocol["StudyEnd"], "", "ISO 8601"),
    ]
    for parameter in parameters:
        if not parameter[3]:
            raise ValueError(f"missing protocol parameter {parameter[1]}")
    for parameter in parameters:
        rows.append([study, "TS", *parameter])
with (output_dir / "ts.csv").open("w", newline="", encoding="utf-8") as target:
    writer = csv.writer(target)
    writer.writerow(columns)
    writer.writerows(rows)
