#!/usr/bin/env python3
"""Each finished job's time in a workflow run, from GitHub's jobs API
(`/actions/runs/<id>/jobs`): a table for the run's summary, and a warning
for every job over the 2-minute budget (docs/notes/ci-speed.md), so a job
that slows down a few seconds at a time shows before anyone has to look.
Warns, never fails: a cold cache runs long by design.
Usage: job-times.py JOBS_JSON SUMMARY_FILE"""

import json
import sys
from datetime import datetime

BUDGET_S = 120


def seconds(job):
    t = lambda s: datetime.fromisoformat(s.replace("Z", "+00:00"))
    return round((t(job["completed_at"]) - t(job["started_at"])).total_seconds())


def main(src, summary):
    with open(src) as f:
        jobs = json.load(f)["jobs"]
    times = sorted(((seconds(j), j["name"]) for j in jobs
                    if j["completed_at"] and j["conclusion"] != "skipped"), reverse=True)
    with open(summary, "a") as out:
        out.write(f"### Job times (budget {BUDGET_S} s)\n\n| Job | Time |\n|---|---|\n")
        for s, name in times:
            out.write(f"| {name} | {s} s |\n")
            if s > BUDGET_S:
                print(f"::warning::{name} took {s} s, over the {BUDGET_S} s budget")


if __name__ == "__main__":
    main(*sys.argv[1:])
