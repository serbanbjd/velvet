#!/usr/bin/env python3
"""Helper for .github/workflows/claude-review.yml. Standard library only.

  review.py previous OUT.json            earlier Claude findings on this PR (for the reviewer)
  review.py post FINDINGS.json VERDICTS.json
                                         post the confirmed findings as one PR review

Reads GITHUB_TOKEN, GITHUB_REPOSITORY, PR_NUMBER, HEAD_SHA, GITHUB_SERVER_URL,
GITHUB_RUN_ID and GITHUB_STEP_SUMMARY from the environment.
"""

import hashlib
import json
import os
import re
import sys
import urllib.error
import urllib.request

MARKER = "<!-- claude-review"
API = os.environ.get("GITHUB_API_URL", "https://api.github.com")
REPO = os.environ.get("GITHUB_REPOSITORY", "")
PR = os.environ.get("PR_NUMBER", "")
SEVERITY_ORDER = {"blocker": 0, "major": 1, "minor": 2}
SEVERITY_LABEL = {"blocker": "🔴 Blocker", "major": "🟠 Major", "minor": "🟡 Minor"}


def gh(method, path, body=None):
    req = urllib.request.Request(
        API + path,
        method=method,
        data=json.dumps(body).encode() if body is not None else None,
        headers={
            "Authorization": "Bearer " + os.environ["GITHUB_TOKEN"],
            "Accept": "application/vnd.github+json",
            "X-GitHub-Api-Version": "2022-11-28",
            "Content-Type": "application/json",
        },
    )
    with urllib.request.urlopen(req) as resp:
        raw = resp.read()
        return json.loads(raw) if raw else None


def gh_all(path):
    items, page = [], 1
    while True:
        sep = "&" if "?" in path else "?"
        batch = gh("GET", f"{path}{sep}per_page=100&page={page}")
        items.extend(batch)
        if len(batch) < 100:
            return items
        page += 1


def load(path):
    try:
        with open(path) as f:
            text = f.read().strip()
        return json.loads(text) if text else {}
    except (OSError, json.JSONDecodeError) as e:
        print(f"::warning::could not read {path}: {e}")
        return {}


def fingerprint(path, title):
    norm = re.sub(r"[^a-z0-9]+", " ", title.lower()).strip()
    return hashlib.sha1(f"{path}|{norm}".encode()).hexdigest()[:12]


def previous(out_path):
    found = []
    for c in gh_all(f"/repos/{REPO}/pulls/{PR}/comments"):
        if MARKER in (c.get("body") or ""):
            first = c["body"].split("\n", 1)[0]
            found.append({"path": c.get("path"), "line": c.get("line") or c.get("original_line"), "comment": first})
    for r in gh_all(f"/repos/{REPO}/pulls/{PR}/reviews"):
        body = r.get("body") or ""
        if MARKER in body:
            # Findings that could not be posted inline live in the review body.
            for m in re.finditer(r"^- \*\*(.+?)\*\* `([^`]+)`", body, re.M):
                found.append({"path": m.group(2), "comment": m.group(1)})
    with open(out_path, "w") as f:
        json.dump(found, f, indent=1)
    print(f"{len(found)} earlier findings written to {out_path}")


def commentable_lines():
    """New-side line numbers that appear in the PR diff, per file."""
    lines = {}
    for f in gh_all(f"/repos/{REPO}/pulls/{PR}/files"):
        allowed, new = set(), 0
        for row in (f.get("patch") or "").split("\n"):
            m = re.match(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@", row)
            if m:
                new = int(m.group(1))
                continue
            if row.startswith("-") or row.startswith("\\"):
                continue
            allowed.add(new)
            new += 1
        lines[f["filename"]] = allowed
    return lines


def finding_body(f, reason):
    fp = fingerprint(f["path"], f["title"])
    parts = [
        f"**{SEVERITY_LABEL[f['severity']]} · {f['category']}:** {f['title']} {MARKER} fp={fp} -->",
        "",
        f"**Failure scenario:** {f['failure_scenario']}",
    ]
    if f.get("suggestion"):
        parts += ["", f"**Suggested fix:** {f['suggestion']}"]
    parts += ["", f"<sub>Validated: {reason}</sub>"]
    return "\n".join(parts)


def post(findings_path, verdicts_path):
    review = load(findings_path)
    findings = {f["id"]: f for f in review.get("findings", [])}
    verdicts = {v["id"]: v for v in load(verdicts_path).get("verdicts", [])}

    confirmed, dropped = [], []
    for fid, f in findings.items():
        v = verdicts.get(fid, {"verdict": "uncertain", "reason": "The validator returned no verdict."})
        if v["verdict"] == "confirmed":
            f = dict(f, severity=v.get("severity") or f["severity"], line=v.get("line") or f["line"])
            confirmed.append((f, v["reason"]))
        else:
            dropped.append((f, v))
    confirmed.sort(key=lambda fv: (SEVERITY_ORDER[fv[0]["severity"]], fv[0]["path"], fv[0]["line"]))

    existing = set()
    for c in gh_all(f"/repos/{REPO}/pulls/{PR}/comments"):
        m = re.search(r"fp=([0-9a-f]{12})", c.get("body") or "")
        if MARKER in (c.get("body") or "") and m:
            existing.add(m.group(1))
    repeats = [fv for fv in confirmed if fingerprint(fv[0]["path"], fv[0]["title"]) in existing]
    confirmed = [fv for fv in confirmed if fv not in repeats]

    diff_lines = commentable_lines()
    inline, in_body = [], []
    for f, reason in confirmed:
        (inline if f["line"] in diff_lines.get(f["path"], set()) else in_body).append((f, reason))

    server = os.environ.get("GITHUB_SERVER_URL", "https://github.com")
    run_url = f"{server}/{REPO}/actions/runs/{os.environ.get('GITHUB_RUN_ID', '')}"
    protocol_url = f"{server}/{REPO}/blob/{os.environ.get('HEAD_SHA', 'HEAD')}/.github/claude-review/REVIEW.md"
    counts = {s: sum(1 for f, _ in confirmed if f["severity"] == s) for s in SEVERITY_ORDER}
    head = ", ".join(f"{n} {s}" for s, n in counts.items() if n) or "none"
    already_reviewed = any(MARKER in (r.get("body") or "") for r in gh_all(f"/repos/{REPO}/pulls/{PR}/reviews"))
    sha = os.environ.get("HEAD_SHA", "")[:7]
    dropped_note = (
        f"The validator dropped {len(dropped)} of {len(findings)} candidates"
        + (f"; {len(repeats)} confirmed findings were already posted earlier." if repeats else ".")
    )
    if confirmed or not already_reviewed:
        lines = [f"### Claude review {MARKER} -->", "", f"**Confirmed findings:** {head}. {dropped_note}"]
    else:
        # A re-run after new commits with nothing new to report still says so, so the PR
        # shows the latest commit was reviewed. Earlier findings stay where they were posted.
        lines = [
            f"### Claude re-review {MARKER} -->",
            "",
            f"✅ **No new findings** at `{sha}`. {dropped_note}",
        ]
    if review.get("summary"):
        lines += ["", review["summary"]]
    if in_body:
        lines += ["", "**Findings outside the diff lines:**", ""]
        for f, reason in in_body:
            lines.append(f"- **{SEVERITY_LABEL[f['severity']]}: {f['title']}** `{f['path']}:{f['line']}`: {f['failure_scenario']}")
    if dropped:
        lines += ["", f"<details><summary>Dropped by the validator ({len(dropped)})</summary>", ""]
        for f, v in dropped:
            lines.append(f"- _{v['verdict']}_ · `{f['path']}:{f['line']}` {f['title']}: {v['reason']}")
        lines += ["", "</details>"]
    lines += ["", f"<sub>Two-stage review per [REVIEW.md]({protocol_url}) · [run]({run_url})</sub>"]
    body = "\n".join(lines)

    with open(os.environ.get("GITHUB_STEP_SUMMARY", os.devnull), "a") as s:
        s.write(body + "\n")

    payload = {
        "commit_id": os.environ["HEAD_SHA"],
        "event": "COMMENT",
        "body": body,
        "comments": [
            {"path": f["path"], "line": f["line"], "side": "RIGHT", "body": finding_body(f, reason)}
            for f, reason in inline
        ],
    }
    try:
        gh("POST", f"/repos/{REPO}/pulls/{PR}/reviews", payload)
    except urllib.error.HTTPError as e:
        # A line GitHub will not accept: fall back to listing everything in the body.
        print(f"::warning::inline review failed ({e.code}: {e.read()[:300]!r}); posting without inline comments")
        extra = ["", "**Findings:**", ""] + [
            f"- **{SEVERITY_LABEL[f['severity']]}: {f['title']}** `{f['path']}:{f['line']}`: {f['failure_scenario']}"
            for f, _ in inline
        ]
        payload.update(body=body + "\n".join(extra), comments=[])
        gh("POST", f"/repos/{REPO}/pulls/{PR}/reviews", payload)
    print(f"Posted review: {len(inline)} inline, {len(in_body)} in body, {len(dropped)} dropped.")


if __name__ == "__main__":
    if sys.argv[1:2] == ["previous"]:
        previous(sys.argv[2])
    elif sys.argv[1:2] == ["post"]:
        post(sys.argv[2], sys.argv[3])
    else:
        sys.exit(__doc__)
