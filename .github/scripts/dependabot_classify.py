"""Classify Dependabot pull requests for update type and human review priority.

Aligns with rust-pptx Dependabot config:
- cargo weekly group `cargo-minor-and-patch` (minor/patch only)
- github-actions weekly group `github-actions`

No auto-approve or merge; unknown inputs require explicit human confirmation.
"""

from __future__ import annotations

import argparse
import re
import sys
from dataclasses import dataclass
from typing import Final

# Prefixes from .github/dependabot.yml commit-message.prefix
_CARGO_PREFIX: Final = "chore(deps):"
_CI_PREFIX: Final = "chore(ci):"

_VERSION_PAIR: Final = re.compile(
    r"from\s+['\"]?([vV]?\d[\w.-]*)['\"]?\s+to\s+['\"]?([vV]?\d[\w.-]*)['\"]?",
    re.IGNORECASE,
)
_GROUP_MINOR_PATCH: Final = re.compile(
    r"cargo-minor-and-patch",
    re.IGNORECASE,
)
_GROUP_GITHUB_ACTIONS: Final = re.compile(
    r"github-actions\s+group",
    re.IGNORECASE,
)
_BODY_MAJOR: Final = re.compile(
    r"from\s+['\"]?([vV]?\d[\w.-]*)['\"]?\s+to\s+['\"]?([vV]?\d[\w.-]*)['\"]?",
    re.IGNORECASE,
)


def _strip_v(version: str) -> str:
    return version[1:] if version.lower().startswith("v") else version


def _parse_semver_triplet(version: str) -> tuple[int, int, int] | None:
    cleaned = _strip_v(version.strip())
    # Take numeric prefix only (1.2.3-beta -> 1.2.3)
    match = re.match(r"^(\d+)(?:\.(\d+))?(?:\.(\d+))?", cleaned)
    if not match:
        return None
    major = int(match.group(1))
    minor = int(match.group(2) or 0)
    patch = int(match.group(3) or 0)
    return major, minor, patch


def _semver_delta(old: str, new: str) -> str | None:
    old_t = _parse_semver_triplet(old)
    new_t = _parse_semver_triplet(new)
    if old_t is None or new_t is None:
        return None
    if new_t[0] > old_t[0]:
        return "major"
    if new_t[1] > old_t[1]:
        return "minor"
    if new_t[2] > old_t[2]:
        return "patch"
    return "unchanged"


def _highest_delta_in_text(text: str) -> str | None:
    best: str | None = None
    rank = {"major": 3, "minor": 2, "patch": 1, "unchanged": 0}
    for match in _BODY_MAJOR.finditer(text):
        delta = _semver_delta(match.group(1), match.group(2))
        if delta is None or delta == "unchanged":
            continue
        if best is None or rank[delta] > rank[best]:
            best = delta
    return best


def _priority_for(
    ecosystem: str,
    update_kind: str,
    *,
    needs_confirmation: bool,
) -> str:
    if needs_confirmation or update_kind == "unknown":
        return "needs_confirmation"
    if update_kind == "major":
        return "high"
    if ecosystem == "github-actions":
        return "medium"
    if update_kind in ("grouped_minor_patch", "grouped", "minor"):
        return "medium"
    if update_kind == "patch":
        return "low"
    if update_kind == "version_bump":
        # actions often use simple major-only tags (6 -> 7)
        return "medium"
    return "needs_confirmation"


@dataclass(frozen=True)
class Classification:
    ecosystem: str
    update_kind: str
    review_priority: str
    needs_confirmation: bool
    summary: str

    def to_summary_lines(self) -> str:
        confirm = " はい（要確認）" if self.needs_confirmation else " いいえ"
        return (
            f"| {self.ecosystem} | {self.update_kind} | "
            f"{self.review_priority} |{confirm} | {self.summary} |"
        )


def classify_dependabot_pr(title: str, body: str | None) -> Classification:
    title_stripped = title.strip()
    body_text = body or ""

    if title_stripped.lower().startswith(_CARGO_PREFIX):
        ecosystem = "cargo"
    elif title_stripped.lower().startswith(_CI_PREFIX):
        ecosystem = "github-actions"
    else:
        return Classification(
            ecosystem="unknown",
            update_kind="unknown",
            review_priority="needs_confirmation",
            needs_confirmation=True,
            summary="Dependabot 以外または未対応の PR タイトル形式",
        )

    lower_title = title_stripped.lower()

    if _GROUP_MINOR_PATCH.search(lower_title) or _GROUP_MINOR_PATCH.search(
        body_text
    ):
        body_delta = _highest_delta_in_text(body_text)
        if body_delta == "major":
            kind = "major"
            summary = "グループ PR 内に major 更新を検出"
            needs = False
            priority = "high"
        elif body_delta in ("minor", "patch"):
            kind = "grouped_minor_patch"
            summary = f"cargo-minor-and-patch グループ（本文で {body_delta} を検出）"
            needs = False
            priority = _priority_for(ecosystem, kind, needs_confirmation=False)
        else:
            kind = "grouped_minor_patch"
            summary = (
                "cargo-minor-and-patch グループ（本文から更新種別を未検証）"
            )
            needs = True
            priority = "needs_confirmation"
        return Classification(
            ecosystem=ecosystem,
            update_kind=kind,
            review_priority=priority,
            needs_confirmation=needs,
            summary=summary,
        )

    if _GROUP_GITHUB_ACTIONS.search(lower_title) or (
        ecosystem == "github-actions" and "group" in lower_title
    ):
        return Classification(
            ecosystem=ecosystem,
            update_kind="grouped",
            review_priority="medium",
            needs_confirmation=False,
            summary="github-actions グループ更新",
        )

    pair = _VERSION_PAIR.search(title_stripped)
    if pair is None:
        pair = _VERSION_PAIR.search(body_text)

    if pair is None:
        return Classification(
            ecosystem=ecosystem,
            update_kind="unknown",
            review_priority="needs_confirmation",
            needs_confirmation=True,
            summary="バージョン範囲を解析できませんでした",
        )

    old_v, new_v = pair.group(1), pair.group(2)
    delta = _semver_delta(old_v, new_v)
    if delta is None:
        return Classification(
            ecosystem=ecosystem,
            update_kind="unknown",
            review_priority="needs_confirmation",
            needs_confirmation=True,
            summary=f"セムバー解析失敗: {old_v} → {new_v}",
        )
    if delta == "unchanged":
        return Classification(
            ecosystem=ecosystem,
            update_kind="unknown",
            review_priority="needs_confirmation",
            needs_confirmation=True,
            summary=f"バージョン変化なし: {old_v} → {new_v}",
        )

    if ecosystem == "github-actions":
        kind = "version_bump"
        summary = f"Actions {old_v} → {new_v} ({delta})"
    else:
        kind = delta
        summary = f"cargo {old_v} → {new_v} ({delta})"

    priority = _priority_for(
        ecosystem, kind, needs_confirmation=False
    )
    return Classification(
        ecosystem=ecosystem,
        update_kind=kind,
        review_priority=priority,
        needs_confirmation=False,
        summary=summary,
    )


def _safe_inline_markdown(text: str) -> str:
    return text.replace("|", "\\|").replace("\n", " ").strip()


def _markdown_report(title: str, result: Classification) -> str:
    safe_title = _safe_inline_markdown(title)
    safe_summary = _safe_inline_markdown(result.summary)
    header = (
        "## Dependabot レビュー指標\n\n"
        "自動承認・マージは行いません。優先度は人手レビューの目安です。\n\n"
        f"**PR タイトル:** {safe_title}\n\n"
        "| ecosystem | update_kind | review_priority | 要確認 | summary |\n"
        "| --- | --- | --- | --- | --- |\n"
    )
    row = (
        f"| {result.ecosystem} | {result.update_kind} | "
        f"{result.review_priority} |"
        f"{' はい（要確認）' if result.needs_confirmation else ' いいえ'} | "
        f"{safe_summary} |"
    )
    return header + row + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Classify a Dependabot PR for review priority"
    )
    parser.add_argument("--title", required=True)
    parser.add_argument("--body", default="")
    parser.add_argument(
        "--github-step-summary",
        action="store_true",
        help="Append markdown report to GITHUB_STEP_SUMMARY",
    )
    args = parser.parse_args()

    result = classify_dependabot_pr(args.title, args.body or None)
    report = _markdown_report(args.title, result)
    print(report)

    if args.github_step_summary:
        import os

        path = os.environ.get("GITHUB_STEP_SUMMARY")
        if path:
            with open(path, "a", encoding="utf-8") as fh:
                fh.write(report)
                fh.write("\n")

    if result.needs_confirmation:
        print(
            "::warning::Dependabot PR classification uncertain — "
            "human confirmation required",
            file=sys.stderr,
        )

    # Always success: hints only, no auto-merge gate.
    return 0


if __name__ == "__main__":
    raise SystemExit(main())