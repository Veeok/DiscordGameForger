"""Build the trimmed, committed test fixture from a full Discord detectable snapshot.

Usage: python -I tools/make_fixture.py <full-detectable.json> <out-sample.json>

Deterministic: keeps every known edge case plus a stable id-based sample, so the
golden oracle (tools/golden-oracle) can be re-run on the result.
"""

import json
import sys

DISALLOWED = set('<>"\\|*?~')
SAMPLE_EVERY = 60  # ~170 ordinary games out of ~10.5k


def win32(app):
    return [e for e in (app.get("executables") or []) if e.get("os") == "win32"]


def main(src, dst):
    apps = json.load(open(src, encoding="utf-8"))
    keep = {}

    def add(app):
        keep[app["id"]] = app

    by_lower = {}
    for app in apps:
        by_lower.setdefault(app["name"].strip().lower(), []).append(app)

    no_exe = 0
    for i, app in enumerate(sorted(apps, key=lambda a: a["id"])):
        exes = app.get("executables") or []
        names = [e["name"] for e in win32(app)]
        if any(any(c in DISALLOWED for c in n) or ".." in n for n in names):
            add(app)  # rejected-by-C# executables (incl. ">" entries)
        elif any(e.get("arguments") for e in exes):
            add(app)
        elif app["name"] != app["name"].strip():
            add(app)  # trailing "\r"
        elif any(ord(c) > 127 for c in app["name"]):
            if sum(1 for a in keep.values() if any(ord(c) > 127 for c in a["name"])) < 12:
                add(app)
        elif exes and not names:
            add(app)  # executables, but none for win32
        elif not exes and no_exe < 25:
            no_exe += 1
            add(app)  # dropped by the loader
        elif i % SAMPLE_EVERY == 0:
            add(app)

    dup_groups = [g for g in by_lower.values() if len(g) > 1 and any(a.get("executables") for a in g)]
    for group in dup_groups[:6]:
        for app in group:
            add(app)

    out = sorted(keep.values(), key=lambda a: a["id"])
    with open(dst, "w", encoding="utf-8", newline="\n") as f:
        json.dump(out, f, ensure_ascii=False, indent=1)
    with_exe = sum(1 for a in out if a.get("executables"))
    print(f"apps={len(out)} with_executables={with_exe} source_apps={len(apps)}")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
