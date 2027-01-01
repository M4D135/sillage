"""Transmettre la mire TS complète au moniteur local pendant cinq minutes."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--arrivees",type=Path,help="Créer le relevé des instants de réception en ns")
args = parser.parse_args()
capture = [args.arrivees] if args.arrivees else []
release = Path("target/release")
seconds = 300
with tempfile.TemporaryFile() as logs:
    with subprocess.Popen([release/"examples/continu", str(seconds), "reel"],
                          stdout=subprocess.PIPE, stderr=logs) as source:
        try:
            receiver = subprocess.run([release/"vibe-lib", "pcr", "-", "256", *capture],
                                      stdin=source.stdout, capture_output=True, check=True)
        finally:
            source.stdout.close()
        logs.seek(0)
        output = logs.read()
        if source.wait():
            raise RuntimeError(output.decode())
        producer = json.loads(output)
result = json.loads(receiver.stdout)
progress = [json.loads(line) for line in receiver.stderr.splitlines()]
print(json.dumps({"source": producer, "reception": result, "progression": progress},
                 ensure_ascii=False, indent=2))
assert producer["frames"] == seconds * 25
assert producer["max_av_us"] <= 25
assert result["packets"] == seconds // 4 * (Path("tests/flux/avc.ts").stat().st_size // 188)
assert result["samples"] == producer["pcr_count"] == 3900
assert result["wraps"] == 1 and result["discontinuities"] == 0
assert result["damaged"] == 0 and result["duplicates"] == 0
assert len(progress) >= 25
for report in [producer["emission"], result]:
    assert abs(report["robust_ppm"] - 25) <= 25
    assert abs(report["drift_ppm"] - 25) <= 25
