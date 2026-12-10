"""Tests for scripts/ci/job-times.py: python3 -I scripts/ci/job_times_test.py"""

import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))


def job(name, start, end, conclusion="success"):
    """A job as GitHub's jobs API lists it, between two times of 2026-01-01."""
    return {"name": name, "status": "completed", "conclusion": conclusion,
            "started_at": f"2026-01-01T00:{start}Z", "completed_at": f"2026-01-01T00:{end}Z"}


def run(*jobs):
    with tempfile.TemporaryDirectory() as t:
        src = os.path.join(t, "jobs.json")
        summary = os.path.join(t, "summary.md")
        with open(src, "w") as f:
            json.dump({"jobs": list(jobs)}, f)
        r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "job-times.py"), src, summary],
                           capture_output=True, text=True)
        with open(summary) as f:
            return r, f.read()


# A job over the 2-minute budget is warned about, by name and time; one within it is not.
r, summary = run(job("test (5)", "01:00", "03:01"), job("fmt", "01:00", "01:20"))
assert r.returncode == 0, r.stderr
assert "::warning::test (5) took 121 s, over the 120 s budget" in r.stdout, r.stdout
assert "fmt" not in r.stdout, r.stdout

# The summary lists every finished job, slowest first; a job still running
# (this one, the publish job) or skipped has no time and is left out.
running = {"name": "rust", "status": "in_progress", "conclusion": None,
           "started_at": "2026-01-01T00:04:00Z", "completed_at": None}
skipped = {"name": "test-build-it-deps", "status": "completed", "conclusion": "skipped",
           "started_at": "2026-01-01T00:00:00Z", "completed_at": "2026-01-01T00:00:00Z"}
r, summary = run(job("fmt", "01:00", "01:20"), running, skipped, job("test (5)", "01:00", "03:01"))
assert r.returncode == 0, r.stderr
rows = [l for l in summary.splitlines() if l.startswith("| ") and "s |" in l]
assert rows == ["| test (5) | 121 s |", "| fmt | 20 s |"], summary

print("job-times: ok")
