"""Seed a StudySpace database with SYNTHETIC data for visual review and manual testing.

Dev tooling only. Point it at a scratch data dir (the app must have run once with
STUDYSPACE_DATA_DIR=<dir> so migrations exist):

    python -I scripts/dev/seed_demo.py <data_dir>

All names and numbers are invented fixtures, never real academic data.
"""

import sqlite3
import sys
import time
import uuid
from datetime import datetime, timedelta
from pathlib import Path

NOW = int(time.time() * 1000)
DAY = 86_400_000


def uid() -> str:
    return str(uuid.uuid4())


def main(data_dir: str) -> None:
    db = sqlite3.connect(Path(data_dir) / "studyspace.sqlite3")
    db.execute("PRAGMA foreign_keys = ON")
    c = db.cursor()
    tz = c.execute("SELECT timezone FROM settings WHERE id = 1").fetchone()[0]
    c.execute("UPDATE settings SET onboarding_completed_at = ?, profile_name = 'Sam' WHERE id = 1", (NOW,))

    sem = uid()
    c.execute("INSERT INTO semester(id,label,start_date,end_date,created_at,updated_at) VALUES (?,?,?,?,?,?)",
              (sem, "Spring 2027", "2027-01-11", "2027-05-28", NOW, NOW))

    courses = [
        ("FIN 301", "Corporate Finance and Valuation", "ink", "Prof. Example", 12, 7,
         ["Introduction", "Time value of money", "Bonds", "Stocks", "NPV and other rules", "WACC", "Capital structure",
          "Payout policy", "Options", "Real options", "Mergers", "Risk management"]),
        ("LAW 210", "Contract Law", "clay", None, 10, 3,
         ["Offer", "Acceptance", "Consideration", "Intention", "Terms", "Misrepresentation", "Mistake", "Duress", "Frustration", "Remedies"]),
        ("STA 110", "Introductory Statistics", "pine", None, 8, 0,
         ["Descriptive statistics", "Probability", "Distributions", "Sampling", "Estimation", "Hypothesis tests", "Regression", "ANOVA"]),
    ]
    statuses = ["relearn", "redo", "mastered_revisit", "mastered", "not_tested", "not_tested", "redo", "mastered"]
    for ci, (code, title, color, prof, n_ch, n_read, names) in enumerate(courses):
        cid = uid()
        c.execute("""INSERT INTO course(id,semester_id,code,title,professor,color,source_policy,pinned,created_at,updated_at,last_opened_at)
                     VALUES (?,?,?,?,?,?,?,?,?,?,?)""",
                  (cid, sem, code, title, prof, color, "strict", 1 if ci < 2 else 0, NOW - ci * DAY, NOW, NOW - ci * 3600_000))
        c.execute("INSERT INTO cheat_sheet(id,course_id,title,created_at,updated_at) VALUES (?,?,?,?,?)",
                  (uid(), cid, "Course cheat sheet", NOW, NOW))
        for i, name in enumerate(names[:n_ch]):
            ch = uid()
            c.execute("""INSERT INTO chapter(id,course_id,name,sort_order,reading_state,created_at,updated_at)
                         VALUES (?,?,?,?,?,?,?)""",
                      (ch, cid, name, i, "read" if i < n_read else ("in_progress" if i == n_read else "unread"), NOW, NOW))
            if ci == 2:
                continue  # STA 110 has no confirmed topics yet -> N/A meters
            for t in range(4):
                tid = uid()
                c.execute("""INSERT INTO topic(id,course_id,chapter_id,title,concept_type,inventory_status,origin,sort_order,created_at,updated_at)
                             VALUES (?,?,?,?,?,?,?,?,?,?)""",
                          (tid, cid, ch, f"{name} — concept {t + 1}", ["definition", "comparison", "list", "case"][t],
                           "confirmed", "manual", t, NOW, NOW))
                st = statuses[(i * 4 + t + ci) % len(statuses)] if i < 6 else "not_tested"
                if st != "not_tested":
                    # No graded attempts back these synthetic statuses, so they are seeded as
                    # manual entries (the app discloses them as "set without graded answers").
                    c.execute("""INSERT INTO mastery_record(subject_kind,subject_id,course_id,status,manual_override,updated_at)
                                 VALUES ('topic',?,?,?,1,?)""", (tid, cid, st, NOW))
        if ci < 2:
            # Round local times (09:00) so synthetic deadlines don't look like time-zone bugs.
            local = datetime.now().astimezone().replace(hour=9, minute=0, second=0, microsecond=0) + timedelta(days=9 if ci == 0 else 15)
            due = int(local.timestamp() * 1000)
            c.execute("""INSERT INTO assessment(id,course_id,title,kind,due_at,timezone,weight,created_at,updated_at)
                         VALUES (?,?,?,?,?,?,?,?,?)""",
                      (uid(), cid, "Midterm" if ci == 0 else "Essay", "midterm" if ci == 0 else "other", due, tz, 30, NOW, NOW))

    c.execute("""INSERT INTO availability_rule(id,kind,label,weekdays,start_minute,end_minute,timezone,created_at,updated_at)
                 VALUES (?,?,?,?,?,?,?,?,?)""", (uid(), "study_window", "Weekdays", 0b0011111, 9 * 60, 18 * 60, tz, NOW, NOW))
    c.execute("""INSERT INTO availability_rule(id,kind,label,weekdays,start_minute,end_minute,timezone,created_at,updated_at)
                 VALUES (?,?,?,?,?,?,?,?,?)""", (uid(), "sleep", "", 127, 23 * 60 + 30, 7 * 60, tz, NOW, NOW))
    db.commit()
    db.close()
    print("seeded", data_dir)


if __name__ == "__main__":
    main(sys.argv[1])
