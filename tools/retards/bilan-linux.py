import sys

from bilan import report

# Sans option, la première série du Spark
report("spark-blocs" if "--blocs" in sys.argv[1:] else "spark", "16", "3.0.20")
