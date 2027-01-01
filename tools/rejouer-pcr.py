"""Rejouer les points du banc de cinq minutes avec les dates de réception conservées."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("mesure", type=Path)
parser.add_argument("arrivees", type=Path)
args = parser.parse_args()
previous = json.loads(args.mesure.read_text())
times = args.arrivees.read_bytes().splitlines(keepends=True)
release = Path("target/release")
data = subprocess.check_output([release/"examples/continu","300","export"])
assert len(data) == len(times) * 188 == previous["reception"]["packets"] * 188
checks = []
with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp)/"mire.ts"
    ns = Path(tmp)/"temps.txt"
    for record in previous["progression"] + [previous["reception"]]:
        n = record["packets"]
        path.write_bytes(data[:n*188])
        ns.write_bytes(b"".join(times[:n]))
        result = json.loads(subprocess.check_output([release/"vibe-lib","pcr",path,"256",ns]))
        # Les valeurs déjà publiées doivent être identiques après relecture.
        for key, value in record.items():
            assert result[key] == value, (n,key,result[key],value)
        checks.append({k:result[k] for k in ("receipt_ns","samples","drift_ppm",
                                             "low_delay_ppm","robust_ppm","envelope_ppm")})
print(json.dumps({"progression":checks[:-1],"reception":checks[-1],
                  "verified_reports":len(checks)},indent=2))
assert abs(checks[-1]["envelope_ppm"] - 25) <= 25
