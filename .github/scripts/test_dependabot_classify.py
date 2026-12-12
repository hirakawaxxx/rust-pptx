"""Tests for Dependabot PR classification (update type and review priority)."""

from __future__ import annotations

import unittest

from dependabot_classify import Classification, classify_dependabot_pr


class TestClassifyDependabotPr(unittest.TestCase):
    def test_cargo_patch_low_priority(self) -> None:
        title = "chore(deps): bump serde from 1.0.200 to 1.0.210"
        result = classify_dependabot_pr(title, body=None)
        self.assertEqual(result.ecosystem, "cargo")
        self.assertEqual(result.update_kind, "patch")
        self.assertEqual(result.review_priority, "low")
        self.assertFalse(result.needs_confirmation)

    def test_cargo_minor_medium_priority(self) -> None:
        title = "chore(deps): bump tokio from 1.39.0 to 1.40.0"
        result = classify_dependabot_pr(title, body=None)
        self.assertEqual(result.update_kind, "minor")
        self.assertEqual(result.review_priority, "medium")

    def test_cargo_major_high_priority(self) -> None:
        title = "chore(deps): bump hyper from 0.14.28 to 1.0.0"
        result = classify_dependabot_pr(title, body=None)
        self.assertEqual(result.update_kind, "major")
        self.assertEqual(result.review_priority, "high")

    def test_cargo_group_with_body_delta_medium(self) -> None:
        title = (
            "chore(deps): bump the cargo-minor-and-patch group "
            "with 8 updates"
        )
        body = "Updates `serde` from 1.0.200 to 1.0.210"
        result = classify_dependabot_pr(title, body=body)
        self.assertEqual(result.ecosystem, "cargo")
        self.assertEqual(result.update_kind, "grouped_minor_patch")
        self.assertEqual(result.review_priority, "medium")
        self.assertFalse(result.needs_confirmation)

    def test_cargo_group_without_body_versions_needs_confirmation(self) -> None:
        title = (
            "chore(deps): bump the cargo-minor-and-patch group "
            "with 8 updates"
        )
        body = "Bumps the cargo-minor-and-patch group with 8 updates"
        result = classify_dependabot_pr(title, body=body)
        self.assertTrue(result.needs_confirmation)
        self.assertEqual(result.review_priority, "needs_confirmation")

    def test_github_actions_medium(self) -> None:
        title = "chore(ci): bump actions/checkout from 6 to 7"
        result = classify_dependabot_pr(title, body=None)
        self.assertEqual(result.ecosystem, "github-actions")
        self.assertEqual(result.update_kind, "version_bump")
        self.assertEqual(result.review_priority, "medium")

    def test_github_actions_group_medium(self) -> None:
        title = "chore(ci): bump the github-actions group with 3 updates"
        result = classify_dependabot_pr(title, body=None)
        self.assertEqual(result.ecosystem, "github-actions")
        self.assertEqual(result.update_kind, "grouped")
        self.assertEqual(result.review_priority, "medium")

    def test_unknown_prefix_needs_confirmation(self) -> None:
        title = "feat: bump something from 1.0.0 to 2.0.0"
        result = classify_dependabot_pr(title, body=None)
        self.assertEqual(result.update_kind, "unknown")
        self.assertEqual(result.review_priority, "needs_confirmation")
        self.assertTrue(result.needs_confirmation)

    def test_unparseable_versions_needs_confirmation(self) -> None:
        title = "chore(deps): bump foo from latest to newest"
        result = classify_dependabot_pr(title, body=None)
        self.assertTrue(result.needs_confirmation)

    def test_body_major_hint_when_title_is_group_header(self) -> None:
        title = "chore(deps): bump the cargo-minor-and-patch group with 1 update"
        body = (
            "Updates `some-crate` from 1.0.0 to 2.0.0\n\n"
            "<details>\n<summary>some-crate</summary>\n"
        )
        result = classify_dependabot_pr(title, body=body)
        self.assertEqual(result.update_kind, "major")
        self.assertEqual(result.review_priority, "high")

    def test_classification_to_markdown_row(self) -> None:
        c = Classification(
            ecosystem="cargo",
            update_kind="major",
            review_priority="high",
            needs_confirmation=False,
            summary="serde 1.0 → 2.0",
        )
        row = c.to_summary_lines()
        self.assertIn("high", row)
        self.assertIn("major", row)


if __name__ == "__main__":
    unittest.main()