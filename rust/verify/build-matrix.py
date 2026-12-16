#!/usr/bin/env python3
"""Rebuilds PROMPT-INSTRUCTION-MATRIX.md from the second-pass ("re-check") verdicts.

Rule 48 of AGENTS.md requires following every user prompt one by one, which
needs exactly one verifiable row per prompt, numbered exactly as
TOTAL-PROMPTS.MD numbers them (1-based, chronological, post-dedup).

Inputs
------
* TOTAL-PROMPTS.MD — the 939 deduped prompts. The anchor column is cut from
  this file so every row's text provably matches the source document.
* audit/prompts/chunk-{1..5}.tsv — the first audit
  (number|class|state|evidence|note). Its verdicts are PRESERVED and cited as
  history only; they are never promoted to a current state by this script.
* audit/prompts/recheck-*.tsv — the second pass against the CURRENT tree:
  number|old class/old state|verdict|evidence [P:"anchor"]

Rules baked in (an auditability contract, not a convenience)
-----------------------------------------------------------
* A state is never invented. A prompt with no re-check row is UNVERIFIED and
  carries a documented reason naming the file that should have covered it.
* Every verified row names the recheck TSV it came from in its Source cell,
  so any row can be traced back to its evidence file.
* The build REFUSES (non-zero exit) instead of guessing when it sees: a
  verdict outside the table below, a duplicate prompt number across recheck
  files, a number outside 1..939, a number outside its file's declared range,
  a recheck row whose old class/state contradicts the first-audit chunks, a
  mismatch between mapped class and old class (outside the MISCLASSIFIED
  verdicts), an in-file [P:"anchor"] that is not a prefix of the matching
  TOTAL-PROMPTS.MD prompt, or a prompt count other than 939.
* Counts per state are printed to stdout and embedded in the matrix.

A recheck file declared here but absent from disk is expected (some prompts
have not been re-checked yet); its whole range becomes UNVERIFIED rows. Drop
the finished TSV in place and re-run this script to fold it in.
"""
import re
import sys
from collections import Counter, OrderedDict
from pathlib import Path

HERE = Path(__file__).resolve().parent
AUDIT = HERE / "audit" / "prompts"
TOTAL = HERE.parent.parent / "TOTAL-PROMPTS.MD"
OUT = HERE.parent.parent / "PROMPT-INSTRUCTION-MATRIX.md"
ANCHOR_LIMIT = 90
EXPECTED_PROMPTS = 939
CHUNKS = 5  # chunk-1.tsv .. chunk-5.tsv, the preserved first audit (1..939)

# Re-check files of the second pass, in TOTAL-PROMPTS.MD prompt order.
# kind "full"  — the file is meant to carry a row for EVERY prompt in [lo, hi].
# kind "sparse"— the file carries a row only for the prompts that needed one
#                (first-verdict PARTIAL/OPEN/DEFERRED/misclassified); the rest
#                of its range stays UNVERIFIED with its own reason.
RECHECK_FILES = [
    ("recheck-1.tsv", 1, 188, "full"),
    ("recheck-2a.tsv", 189, 282, "full"),
    ("recheck-2c.tsv", 283, 334, "full"),
    ("recheck-2d.tsv", 335, 376, "full"),
    ("recheck-3a.tsv", 377, 470, "full"),
    ("recheck-3b.tsv", 471, 564, "full"),
    ("recheck-45.tsv", 565, 939, "sparse"),
]
# Prompts in this range have no re-check file at all yet.
UNCHECKED_RANGES = []

# Second-pass verdict -> (class, state). Anything not in this table aborts the
# build: the script refuses to invent a state.
VERDICT_MAP = {
    "C-HOLDS": ("C", "NOISE"),
    "C-HOLDS-spot": ("C", "NOISE"),
    "D-HOLDS": ("D", "OUT-OF-SCOPE"),
    "D-HOLDS-spot": ("D", "OUT-OF-SCOPE"),
    "B-DEFERRED-RULE34": ("B", "DEFERRED"),
    "STILL DEFERRED": ("B", "DEFERRED"),
    "NOW DONE": ("A", "DONE"),
    "STILL PARTIAL": ("A", "PARTIAL"),
    "STILL OPEN": ("A", "OPEN"),
    "SUPERSEDED": ("C", "SUPERSEDED"),
    # deliberate reclassifications: mapped class may differ from the old class
    "MISCLASSIFIED-DONE-now-STILL-PARTIAL": ("A", "PARTIAL"),
    "MISCLASSIFIED-NOW-DONE": ("A", "DONE"),
}
# A mapped class may differ from the row's recorded old class only here.
MAY_RECLASSIFY = ("MISCLASSIFIED-DONE-now-STILL-PARTIAL", "MISCLASSIFIED-NOW-DONE")

STATE_ORDER = ["DONE", "PARTIAL", "OPEN", "DEFERRED", "NOISE",
               "OUT-OF-SCOPE", "SUPERSEDED", "UNVERIFIED"]

CLASS_KEY = [
    ("A", "DONE", "A standing instruction the Rust port implements today (re-checked)."),
    ("A", "PARTIAL", "Implemented, with a named gap left (re-checked)."),
    ("A", "OPEN", "A standing instruction the port does not implement (re-checked)."),
    ("B", "DEFERRED", "A deploy/update/restart instruction, held by AGENTS.md rule 34."),
    ("C", "NOISE", "Conversational, a session notice, or a request already answered."),
    ("D", "OUT-OF-SCOPE", "Names the Go tree, or something the port does not contain."),
    ("C", "SUPERSEDED", "Replaced by a later prompt; no independent action left."),
    ("?", "UNVERIFIED",
     "No re-check row exists for this prompt. Any row here is a gap, never a "
     "guessed state; the preserved first-audit verdict is quoted as history."),
]

VERDICT_KEY = [
    ("C-HOLDS, C-HOLDS-spot", "C / NOISE", "noise confirmed against the current tree"),
    ("D-HOLDS, D-HOLDS-spot", "D / OUT-OF-SCOPE", "out-of-scope confirmed against the current tree"),
    ("B-DEFERRED-RULE34, STILL DEFERRED", "B / DEFERRED", "still held by AGENTS.md rule 34 (deploy while the port is incomplete)"),
    ("NOW DONE", "A / DONE", "instruction now implemented in the current tree"),
    ("STILL PARTIAL", "A / PARTIAL", "still implemented with the named gap"),
    ("STILL OPEN", "A / OPEN", "still not implemented"),
    ("SUPERSEDED", "C / SUPERSEDED", "a later prompt supersedes it"),
    ("MISCLASSIFIED-DONE-now-STILL-PARTIAL", "A / PARTIAL", "first audit said DONE; re-check found the named gap still open"),
    ("MISCLASSIFIED-NOW-DONE", "A / DONE", "first audit said NOISE; re-check found a real instruction, now done"),
]


def fail(msg):
    print(f"build-matrix: REFUSING TO BUILD — {msg}", file=sys.stderr)
    sys.exit(1)


def load_prompts():
    text = TOTAL.read_text()
    parts = [part.strip() for part in text.split("\n---\n") if part.strip()]
    if len(parts) != EXPECTED_PROMPTS:
        fail(f"expected {EXPECTED_PROMPTS} prompts in {TOTAL.name}, found {len(parts)}")
    return [" ".join(p.split()) for p in parts]


def load_first_audit():
    """The preserved first audit: number -> (class, state, chunk file)."""
    verdicts = {}
    for chunk in range(1, CHUNKS + 1):
        path = AUDIT / f"chunk-{chunk}.tsv"
        if not path.exists():
            fail(f"first-audit chunk missing: {path}")
        for line in path.read_text().splitlines():
            if not line.strip():
                continue
            fields = line.split("|")
            if len(fields) < 3:
                fail(f"malformed chunk line in {path.name}: {line[:80]}")
            try:
                number = int(fields[0])
            except ValueError:
                fail(f"non-numeric number in {path.name}: {line[:80]}")
            if number in verdicts:
                fail(f"duplicate prompt {number} in first audit ({path.name})")
            verdicts[number] = (fields[1], fields[2], path.name)
    missing = [n for n in range(1, EXPECTED_PROMPTS + 1) if n not in verdicts]
    if missing:
        fail(f"first audit has no verdict for prompts {missing}")
    return verdicts


def anchor_re(rest):
    m = re.search(r'\[P:"(.*?)"\]\s*$', rest)
    return m.group(1) if m else None


def strip_anchor(rest):
    return re.sub(r'\s*\[P:".*?"\]\s*$', "", rest).strip()


def load_rechecks():
    """
    Returns (rows, report) where rows maps number -> dict with keys klass,
    state, verdict, evidence, source; report lists per-file load stats.
    """
    rows = {}
    report = []
    for name, lo, hi, kind in RECHECK_FILES:
        path = AUDIT / name
        if not path.exists():
            report.append((name, lo, hi, kind, 0, "ABSENT — range is UNVERIFIED"))
            continue
        found = 0
        comments = 0
        for line in path.read_text().splitlines():
            if not line.strip():
                continue
            if line.startswith("#"):
                comments += 1
                continue
            fields = line.split("|", 3)
            if len(fields) < 4:
                fail(f"malformed recheck line in {name}: {line[:80]}")
            try:
                number = int(fields[0])
            except ValueError:
                fail(f"non-numeric number in {name}: {line[:80]}")
            if not 1 <= number <= EXPECTED_PROMPTS:
                fail(f"{name} has prompt {number} outside 1..{EXPECTED_PROMPTS}")
            if not lo <= number <= hi:
                fail(f"{name} declares prompts {lo}-{hi} but has row {number}")
            if number in rows:
                fail(f"prompt {number} has re-check rows in {rows[number]['source']} and {name}")
            verdict = fields[2].strip()
            if verdict not in VERDICT_MAP:
                fail(f"{name} prompt {number}: unknown verdict {verdict!r} — "
                     "not in the verdict table, refusing to invent a state")
            old = fields[1].strip()
            if "/" not in old:
                fail(f"{name} prompt {number}: cannot parse old class/state {old!r}")
            old_klass, old_state = old.split("/", 1)
            # SUPERSEDED is a state rather than a class: a superseded standing
            # instruction is still class A, it simply has nothing left to do
            # because a later prompt replaced it. So the class is the row's own.
            if verdict == "SUPERSEDED":
                klass, state = old_klass, "SUPERSEDED"
            else:
                klass, state = VERDICT_MAP[verdict]
            if klass != old_klass and verdict not in MAY_RECLASSIFY:
                fail(f"{name} prompt {number}: verdict {verdict} maps to class "
                     f"{klass} but the row records old class {old_klass}")
            evidence = strip_anchor(fields[3])
            in_anchor = anchor_re(fields[3])
            if not evidence:
                fail(f"{name} prompt {number}: no evidence text")
            rows[number] = dict(klass=klass, state=state, verdict=verdict,
                                evidence=evidence, anchor=in_anchor, source=name,
                                old=f"{old_klass}/{old_state}")
            found += 1
        report.append((name, lo, hi, kind, found,
                       f"loaded {found} rows ({comments} comment lines skipped)"))
    return rows, report


def cross_check(rows, prompts, first_audit):
    """Numbering alignment is the failure mode that would fake the whole
    matrix; verify it against the independent artifacts."""
    problems = []
    for number, row in rows.items():
        if row["anchor"]:
            flat_anchor = " ".join(row["anchor"].split())
            if not prompts[number - 1].startswith(flat_anchor):
                problems.append(f"prompt {number}: recheck anchor {flat_anchor[:60]!r} "
                                f"is not a prefix of TOTAL-PROMPTS.MD prompt {number}")
        old_klass, old_state = row["old"].split("/", 1)
        fa = first_audit[number]
        if (fa[0], fa[1]) != (old_klass, old_state):
            problems.append(f"prompt {number}: recheck {row['source']} records old "
                            f"{old_klass}/{old_state} but first audit ({fa[2]}) "
                            f"has {fa[0]}/{fa[1]}")
    return problems


def covering_file(number):
    """Which declared recheck file was supposed to carry this number."""
    for name, lo, hi, _kind in RECHECK_FILES:
        if lo <= number <= hi:
            return name, lo, hi
    return None, None, None


def unverified_reason(number, first_audit):
    fa = first_audit[number]
    history = f"first audit (preserved, NOT a current verdict): {fa[0]}/{fa[1]} — {fa[2]}"
    for lo, hi, why in UNCHECKED_RANGES:
        if lo <= number <= hi:
            return f"UNVERIFIED — {why}. {history}"
    name, lo, hi = covering_file(number)
    if name is None:
        return f"UNVERIFIED — no re-check file on disk covers this prompt. {history}"
    if not (AUDIT / name).exists():
        return (f"UNVERIFIED — no re-check received: {name} (prompts {lo}-{hi}) "
                f"is not on disk. {history}")
    kind = next(kind for fname, _lo, _hi, kind in RECHECK_FILES if fname == name)
    if kind == "sparse":
        return (f"UNVERIFIED — no re-check row in {name}; the second pass "
                f"re-checked only prompts {lo}-{hi} whose first verdict was "
                f"actionable (PARTIAL/OPEN/DEFERRED/misclassified). {history}")
    return (f"UNVERIFIED — no re-check row in {name} although it covers prompts "
            f"{lo}-{hi}. {history}")


def cell(text):
    return text.replace("|", "\\|")


def anchor(prompt):
    return prompt if len(prompt) <= ANCHOR_LIMIT else prompt[: ANCHOR_LIMIT - 1] + "…"


def build(prompts, rows, first_audit):
    counts = Counter()
    per_class = Counter()
    unverified = []
    source_counts = Counter()
    table = []
    for index in range(1, EXPECTED_PROMPTS + 1):  # emitted in order: no gaps, no dupes
        row = rows.get(index)
        if row is None:
            state = "UNVERIFIED"
            counts[state] += 1
            unverified.append(index)
            table.append((index, anchor(prompts[index - 1]), "?", state,
                          unverified_reason(index, first_audit), "—", "—"))
            continue
        label = f"{row['klass']} / {row['state']}"
        counts[row["state"]] += 1
        per_class[label] += 1
        source_counts[row["source"]] += 1
        table.append((index, anchor(prompts[index - 1]), row["klass"],
                      row["state"], row["evidence"], row["verdict"],
                      row["source"]))
    return table, counts, per_class, unverified, source_counts


def ranges_of(numbers):
    out = []
    start = prev = numbers[0]
    for n in numbers[1:]:
        if n == prev + 1:
            prev = n
            continue
        out.append((start, prev))
        start = prev = n
    out.append((start, prev))
    return out


def main():
    prompts = load_prompts()
    first_audit = load_first_audit()
    rows, report = load_rechecks()
    problems = cross_check(rows, prompts, first_audit)
    if problems:
        for p in problems[:20]:
            print(f"build-matrix: cross-check failed — {p}", file=sys.stderr)
        fail(f"{len(problems)} cross-check failure(s); numbering may not align")

    table, counts, per_class, unverified, source_counts = build(prompts, rows, first_audit)

    print("re-check files:")
    for name, lo, hi, kind, found, note in report:
        print(f"  {name:<16} prompts {lo}-{hi} ({kind}): {note}")
    print("rows per source file: " + ", ".join(f"{s}={c}" for s, c in sorted(source_counts.items())))
    print(f"prompts: {len(prompts)}; rows: {len(table)}; re-checked: {len(rows)}; "
          f"UNVERIFIED: {len(unverified)}")
    print("counts per state:")
    for state in STATE_ORDER:
        print(f"  {state:<14} {counts.get(state, 0)}")
    print("counts per class+state (re-checked rows): " + ", ".join(
        f"{k}={v}" for k, v in sorted(per_class.items())))

    out = []
    out.append("# PROMPT-INSTRUCTION-MATRIX\n")
    out.append(
        "**Source:** `TOTAL-PROMPTS.MD` — every user prompt from all three sessions, "
        "deduped, 939 unique. One row per prompt, numbered exactly as that file "
        "numbers them (1-based, chronological, post-dedup). Anchor = the first words "
        "of the prompt in that file.\n"
    )
    out.append(
        "**Rule 48 of `AGENTS.md`:** every instruction is followed one by one. A prompt "
        "that contradicts the current scope (a deploy prompt while the port is "
        "incomplete) is resolved in favour of the safety rules and marked DEFERRED "
        "here, not followed blindly.\n"
    )
    out.append(
        "**State is the re-check verdict, never invented.** Rows marked UNVERIFIED "
        "have no second-pass row; they name the re-check file that should have "
        "covered them and quote the preserved first-audit verdict as history. A "
        "prompt can back more than one instruction, so class totals need not sum "
        "per-instruction.\n"
    )
    out.append(
        "**Provenance.** The State/Verdict cells come from the re-check TSVs of the "
        "second pass against the current tree; the Source cell names the exact file "
        "a row came from so any row is traceable. The first audit "
        "(`rust/verify/audit/prompts/chunk-1.tsv`..`chunk-5.tsv`) is preserved and "
        "cited only as history.\n"
    )
    out.append("## Class + state key\n")
    out.append("| Class | State | Meaning |\n|---|---|---|")
    for klass, state, meaning in CLASS_KEY:
        out.append(f"| {klass} | {state} | {meaning} |")
    out.append("")
    out.append("## Re-check verdict key (what each verdict maps to)\n")
    out.append("| Verdict in recheck TSV | Class / state | Meaning |\n|---|---|---|")
    for verdict, mapped, meaning in VERDICT_KEY:
        out.append(f"| {verdict} | {mapped} | {meaning} |")
    out.append("")
    out.append("## Audit trail — re-check files at build time\n")
    out.append("| Re-check file | Prompts | Coverage | Rows loaded | Status |\n|---|---|---|---|---|")
    for name, lo, hi, kind, found, note in report:
        status = "on disk" if (AUDIT / name).exists() else "ABSENT — prompts stay UNVERIFIED"
        out.append(f"| {name} | {lo}-{hi} | {kind} | {found} | {status} |")
    out.append("")
    out.append("## Tally\n")
    out.append("### Counts per state (re-checked + unverified)\n")
    out.append("| State | Prompts |\n|---|---|")
    for state in STATE_ORDER:
        out.append(f"| {state} | {counts.get(state, 0)} |")
    out.append(f"| **total rows** | **{len(table)}** |\n")
    out.append("### Re-checked rows per class + state\n")
    out.append("| Class + state | Prompts |\n|---|---|")
    for label, count in sorted(per_class.items()):
        out.append(f"| {label} | {count} |")
    out.append(
        f"| **total re-checked** | **{len(rows)}** |\n"
    )

    out.append("## UNVERIFIED PROMPTS — no re-check row exists\n")
    out.append(
        "These rows are gaps, not verdicts. Nothing here may be read as a current "
        "state: the first-audit verdict quoted per row is preserved history from "
        "`rust/verify/audit/prompts/chunk-*.tsv` only. Each row names the re-check "
        "file that should have covered it; drop the finished TSV in place and re-run "
        "`rust/verify/build-matrix.py` to fold it in.\n"
    )
    if unverified:
        first_counts = Counter()
        for n in unverified:
            fa = first_audit[n]
            first_counts[f"{fa[0]}/{fa[1]} ({fa[2]})"] += 1
        out.append("First-audit distribution of the unverified prompts (history only):\n")
        out.append("| First-audit verdict | Prompts |\n|---|---|")
        for label, count in sorted(first_counts.items(), key=lambda kv: (-kv[1], kv[0])):
            out.append(f"| {label} | {count} |")
        out.append("")
        # group by reason, not by contiguity: one reasons table row per reason
        groups = OrderedDict()
        for n in unverified:
            reason_short = unverified_reason(n, first_audit).split(". first audit")[0]
            groups.setdefault(reason_short, []).append(n)
        out.append("| Prompt range(s) | Count | Reason |\n|---|---|---|")
        for reason_short, ns in groups.items():
            ranges = ", ".join(f"{a}-{b}" if a != b else f"{a}"
                               for a, b in ranges_of(ns))
            out.append(f"| {cell(ranges)} | {len(ns)} | {cell(reason_short)} |")
        out.append("")

    out.append("## Every prompt, one row each\n")
    out.append("| # | Anchor (first words of the prompt) | Class | State | "
               "Evidence (file:line or reason) | Re-check verdict | Source file |")
    out.append("|---|---|---|---|---|---|---|")
    for index, anchor_text, klass, state, evidence, verdict, source in table:
        out.append(f"| {index} | {cell(anchor_text)} | {klass} | {state} | "
                   f"{cell(evidence)} | {verdict} | {source} |")

    OUT.write_text("\n".join(out) + "\n")

    # self-verification: re-read the emitted file and prove the row count and the
    # numbering (first table column being purely digits identifies main rows)
    emitted = []
    for line in OUT.read_text().splitlines():
        if line.startswith("| "):
            first = line.split("|", 3)[1].strip()
            if first.isdigit():
                emitted.append(int(first))
    if emitted != list(range(1, EXPECTED_PROMPTS + 1)):
        fail("emitted matrix rows are not exactly 1..939, in order")
    print(f"verified emitted matrix: {len(emitted)} rows, numbers contiguous "
          f"1..{EXPECTED_PROMPTS} with no gaps or duplicates")
    return 0


if __name__ == "__main__":
    sys.exit(main())