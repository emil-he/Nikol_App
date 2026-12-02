"""Run one SQL statement against a dev database: python -I scripts/dev/sql.py <data_dir> "<sql>" (dev tooling only)."""
import sqlite3, sys
from pathlib import Path
c = sqlite3.connect(Path(sys.argv[1]) / "studyspace.sqlite3")
rows = c.execute(sys.argv[2]).fetchall()
c.commit()
for r in rows:
    print(r)
