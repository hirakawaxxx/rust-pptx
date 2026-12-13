"""Cargo.lock diff hints for dependency PR review (no auto-merge gate).

Flags newly added lockfile packages, especially indirect (transitive) crates, and
version bumps versus a base lockfile (e.g. PR base branch).
"""

from __future__ import annotations

import argparse
import re
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class LockDiff:
    new_packages: list[tuple[str, str]]
    removed_packages: list[tuple[str, str]]
    version_bumps: list[tuple[str, str, str]]
    new_indirect: list[tuple[str, str]]
    new_direct: list[tuple[str, str]]
    bumped_indirect: list[tuple[str, str, str]]

    @property
    def needs_review(self) -> bool:
        return bool(
            self.new_indirect
            or self.new_direct
            or self.bumped_indirect
            or self.removed_packages
        )


def parse_lockfile(path: Path) -> set[tuple[str, str]]:
    data = tomllib.loads(path.read_text(encoding="utf-8"))
    packages: set[tuple[str, str]] = set()
    for entry in data.get("package", []):
        packages.add((entry["name"], entry["version"]))
    return packages


_DEP_KEY = re.compile(r"^[\w-]+(?:\.[\w-]+)*$")


def parse_cargo_toml_direct_deps(path: Path) -> set[str]:
    text = path.read_text(encoding="utf-8")
    direct: set[str] = set()
    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        marker = f"[{section}]"
        if marker not in text:
            continue
        chunk = text.split(marker, 1)[1]
        if "\n[" in chunk:
            chunk = chunk.split("\n[", 1)[0]
        for line in chunk.splitlines():
            stripped = line.strip()
            if not stripped or stripped.startswith("#"):
                continue
            if stripped.startswith("[") and stripped.endswith("]"):
                break
            if "=" not in stripped:
                continue
            key = stripped.split("=", 1)[0].strip()
            if _DEP_KEY.match(key):
                direct.add(key)
    return direct


def _versions_by_name(pairs: set[tuple[str, str]]) -> dict[str, set[str]]:
    by_name: dict[str, set[str]] = {}
    for name, version in pairs:
        by_name.setdefault(name, set()).add(version)
    return by_name


def diff_lockfiles(base: Path, head: Path, manifest: Path) -> LockDiff:
    base_set = parse_lockfile(base)
    head_set = parse_lockfile(head)
    direct = parse_cargo_toml_direct_deps(manifest)

    added = sorted(head_set - base_set)
    removed = sorted(base_set - head_set)

    new_packages = list(added)
    removed_packages = list(removed)

    base_by_name = _versions_by_name(base_set)
    head_by_name = _versions_by_name(head_set)

    version_bumps: list[tuple[str, str, str]] = []
    bumped_indirect: list[tuple[str, str, str]] = []
    for name in sorted(base_by_name.keys() & head_by_name.keys()):
        removed_versions = base_by_name[name] - head_by_name[name]
        added_versions = head_by_name[name] - base_by_name[name]
        for old_v in sorted(removed_versions):
            for new_v in sorted(added_versions):
                version_bumps.append((name, old_v, new_v))
                if name not in direct:
                    bumped_indirect.append((name, old_v, new_v))

    new_crate_names = set(head_by_name) - set(base_by_name)
    new_direct = [(n, v) for n, v in new_packages if n in new_crate_names and n in direct]
    new_indirect = [
        (n, v) for n, v in new_packages if n in new_crate_names and n not in direct
    ]

    return LockDiff(
        new_packages=new_packages,
        removed_packages=removed_packages,
        version_bumps=version_bumps,
        new_indirect=new_indirect,
        new_direct=new_direct,
        bumped_indirect=bumped_indirect,
    )


def _markdown_report(diff: LockDiff) -> str:
    lines = [
        "## Cargo.lock レビュー補助\n",
        "自動マージ判定は行いません。新規・間接依存の確認目安です。\n",
    ]
    if not diff.needs_review and not diff.version_bumps:
        lines.append("_Cargo.lock にパッケージ名の追加・削除はありません。_\n")
        return "".join(lines)

    if diff.new_indirect:
        lines.append("### 新規間接依存（要確認推奨）\n")
        for name, ver in diff.new_indirect:
            lines.append(f"- `{name}` {ver}\n")
    if diff.new_direct:
        lines.append("### 新規直接依存\n")
        for name, ver in diff.new_direct:
            lines.append(f"- `{name}` {ver}\n")
    if diff.bumped_indirect:
        lines.append("### 間接依存のバージョン変更\n")
        for name, old_v, new_v in diff.bumped_indirect:
            lines.append(f"- `{name}` {old_v} → {new_v}\n")
    if diff.removed_packages:
        lines.append("### 削除されたパッケージ\n")
        for name, ver in diff.removed_packages:
            lines.append(f"- `{name}` {ver}\n")
    if diff.version_bumps:
        lines.append("### 全バージョン変更（参照）\n")
        for name, old_v, new_v in diff.version_bumps:
            lines.append(f"- `{name}` {old_v} → {new_v}\n")
    return "".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description="Cargo.lock review hints for PRs")
    parser.add_argument("--base", type=Path, required=True, help="Base Cargo.lock path")
    parser.add_argument("--head", type=Path, required=True, help="Head Cargo.lock path")
    parser.add_argument("--manifest", type=Path, default=Path("Cargo.toml"))
    parser.add_argument(
        "--github-step-summary",
        action="store_true",
        help="Append markdown report to GITHUB_STEP_SUMMARY",
    )
    args = parser.parse_args()

    diff = diff_lockfiles(args.base, args.head, args.manifest)
    report = _markdown_report(diff)
    print(report)

    if diff.new_indirect:
        for name, ver in diff.new_indirect:
            print(
                f"::warning::New indirect dependency in Cargo.lock: {name} {ver}",
                file=sys.stderr,
            )

    if args.github_step_summary:
        import os

        path = os.environ.get("GITHUB_STEP_SUMMARY")
        if path:
            with open(path, "a", encoding="utf-8") as fh:
                fh.write(report)
                fh.write("\n")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())