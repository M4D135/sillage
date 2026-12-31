"""Attendre un répit sur le Mac avant un duel, sans toucher aux autres tâches."""
import os
import subprocess
import sys
import time


def attendre():
    # Deux sondages avant le premier lecteur. L'ordre des deux lecteurs
    # reste alterné. Ne jamais suspendre, effacer ou rejouer une mesure.
    calme = 0
    while calme < 2:
        charge = os.getloadavg()[0]
        cpu = sum(map(float, subprocess.check_output(["ps", "-Ao", "%cpu="], text=True).split()))
        calme = calme + 1 if charge < 5.5 and cpu < 180 else 0
        print(f"Avant duel, charge {charge:.2f}, CPU {cpu:.1f} %, calme {calme}/2",
              file=sys.stderr, flush=True)
        if calme < 2:
            time.sleep(2)


if __name__ == "__main__":
    attendre()
