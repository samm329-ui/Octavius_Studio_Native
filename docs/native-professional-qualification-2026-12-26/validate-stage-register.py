"""Validate audit capture records. Unknown evidence never counts as a pass."""
import json
from pathlib import Path

path = Path(__file__).with_name("stage-register.json")
records = json.loads(path.read_text(encoding="utf-8"))["records"]
stages = ["input", "producer", "transport", "consumer", "presentation", "final"]
fields = ["identity", "input_identity", "output_identity", "position", "geometry", "representation", "backend",
          "transformations", "copies", "timing", "errors", "expected", "observed", "evidence"]
for record in records:
    boundaries = record["boundaries"]
    assert [b["stage"] for b in boundaries] == stages, record["id"]
    for boundary in boundaries:
        assert all(key in boundary for key in fields), (record["id"], boundary["stage"])
        assert boundary["status"] in ("confirmed", "defective", "partial", "unverified")
        if boundary["status"] in ("confirmed", "defective"):
            assert boundary["evidence"] and boundary["observed"] != "unknown", (record["id"], boundary["stage"])
        if boundary["status"] == "unverified":
            assert boundary["output_identity"] == "unknown", (record["id"], boundary["stage"])
    for prior, following in zip(boundaries, boundaries[1:]):
        assert prior["output_identity"] == following["input_identity"], record["id"]
    bad = record.get("first_bad")
    if bad is not None:
        assert bad in stages
        assert boundaries[stages.index(bad)]["status"] == "defective"
        assert record.get("last_good") in stages
        assert stages.index(record["last_good"]) < stages.index(bad)
    print(record["id"], "first_bad=" + str(bad), "statuses=" + ",".join(b["status"] for b in boundaries))
