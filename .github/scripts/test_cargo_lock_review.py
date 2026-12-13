"""Tests for Cargo.lock diff helpers (review hints for dependency PRs)."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from cargo_lock_review import diff_lockfiles, parse_cargo_toml_direct_deps, parse_lockfile


def _write(path: Path, text: str) -> None:
    path.write_text(text, encoding="utf-8")


BASE_LOCK = """\
version = 4

[[package]]
name = "serde"
version = "1.0.200"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "aaa"

[[package]]
name = "serde_derive"
version = "1.0.200"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "bbb"
dependencies = [
 "proc-macro2",
]
"""

HEAD_LOCK_NEW_INDIRECT = """\
version = 4

[[package]]
name = "serde"
version = "1.0.210"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "aaa"

[[package]]
name = "serde_derive"
version = "1.0.210"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "bbb"
dependencies = [
 "proc-macro2",
]

[[package]]
name = "tinystr"
version = "0.7.6"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "ccc"
"""

CARGO_TOML = """\
[package]
name = "demo"

[dependencies]
serde = "1"

[dev-dependencies]
tokio = "1"
"""


class TestCargoLockReview(unittest.TestCase):
    def test_parse_lockfile(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "Cargo.lock"
            _write(path, BASE_LOCK)
            packages = parse_lockfile(path)
        self.assertEqual(
            packages,
            {("serde", "1.0.200"), ("serde_derive", "1.0.200")},
        )

    def test_parse_direct_deps(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "Cargo.toml"
            _write(path, CARGO_TOML)
            direct = parse_cargo_toml_direct_deps(path)
        self.assertEqual(direct, {"serde", "tokio"})

    def test_diff_flags_new_indirect_crate(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp) / "base.lock"
            head = Path(tmp) / "head.lock"
            manifest = Path(tmp) / "Cargo.toml"
            _write(base, BASE_LOCK)
            _write(head, HEAD_LOCK_NEW_INDIRECT)
            _write(manifest, CARGO_TOML)
            result = diff_lockfiles(base, head, manifest)
        self.assertIn(("tinystr", "0.7.6"), result.new_packages)
        self.assertEqual(result.new_indirect, [("tinystr", "0.7.6")])
        self.assertIn(("serde", "1.0.200", "1.0.210"), result.version_bumps)

    def test_diff_duplicate_versions_in_lockfile(self) -> None:
        base = """\
version = 4

[[package]]
name = "syn"
version = "1.0.109"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "syn"
version = "2.0.80"
source = "registry+https://github.com/rust-lang/crates.io-index"
"""
        head = base.replace("1.0.109", "1.0.110")
        with tempfile.TemporaryDirectory() as tmp:
            base_path = Path(tmp) / "base.lock"
            head_path = Path(tmp) / "head.lock"
            manifest = Path(tmp) / "Cargo.toml"
            _write(base_path, base)
            _write(head_path, head)
            _write(manifest, CARGO_TOML)
            result = diff_lockfiles(base_path, head_path, manifest)
        self.assertIn(("syn", "1.0.110"), result.new_packages)
        self.assertIn(("syn", "1.0.109", "1.0.110"), result.version_bumps)

    def test_diff_no_changes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "Cargo.lock"
            manifest = Path(tmp) / "Cargo.toml"
            _write(path, BASE_LOCK)
            _write(manifest, CARGO_TOML)
            result = diff_lockfiles(path, path, manifest)
        self.assertEqual(result.new_packages, [])
        self.assertEqual(result.version_bumps, [])
        self.assertFalse(result.needs_review)


if __name__ == "__main__":
    unittest.main()