"""List outstanding control boundaries from the existing evidence register."""
import json
from collections import Counter
from pathlib import Path

root = Path(__file__).resolve().parent
counts = Counter()
with (root / "control-evidence-register.jsonl").open(encoding="utf-8-sig") as source, \
        (root / "CONTROL_QUALIFICATION_GAPS.jsonl").open("w", encoding="utf-8") as output:
    for line in source:
        row = json.loads(line)
        evidence = row["interaction_evidence"]
        status = "partial test-adapter evidence" if evidence else "interaction unverified"
        counts[status] += 1
        missing = ["production desktop IPC and presentation"]
        if not evidence:
            missing.insert(0, "interaction, native receipt, evaluation and reopen where applicable")
        else:
            missing.insert(0, "untested branches and any boundaries excluded by linked evidence")
        output.write(json.dumps({
            "control": row["control"], "labels": row["labels"], "status": status,
            "source_route": row["source_route"], "existing_evidence": evidence,
            "remaining": missing,
        }, ensure_ascii=False) + "\n")
print(json.dumps(counts))
