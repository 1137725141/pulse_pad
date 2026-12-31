#!/usr/bin/env python3
"""Offline license review and corresponding-source regression tests."""
import copy
import gzip
import json
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

import check_licenses as licenses
import package_source as source


class ReviewTests(unittest.TestCase):
    def setUp(self):
        self.summary = {"assets": {"icon.svg": "fixture"}, "status": {"PASS": 1}}
        self.reviewed = {"inventory": copy.deepcopy(self.summary), "vendor": "a" * 64,
                         "origins": {"icon.svg": {"source": "fixture", "status": "PASS"}}}

    def test_new_versions_and_changed_terms_require_explicit_review(self):
        first, second = "example 1.0.0", "example 1.0.1"
        decisions = {"PASS": {first: "old"}, "BLOCKED": {"prohibited": "old"}}
        status = licenses.review_status
        self.assertEqual(status(decisions, first, "old"), "PASS")
        self.assertEqual(status(decisions, second, "old"), "REVIEW")
        self.assertEqual(status(decisions, first, "new"), "REVIEW")
        self.assertEqual(status(decisions, "prohibited", "new"), "BLOCKED")
        decisions["REVIEW"] = {first: "new"}
        with self.assertRaisesRegex(ValueError, "Conflicting reviews"):
            status(decisions, first, "new")

    def test_changes_require_a_new_review(self):
        licenses.validate_review(self.summary, self.reviewed, True)
        self.summary["assets"]["extra.ttf"] = "fixture"
        with self.assertRaisesRegex(ValueError, "resource changed"):
            licenses.validate_review(self.summary, self.reviewed, False)
        self.reviewed["inventory"] = self.summary
        with self.assertRaisesRegex(ValueError, "asset origins"):
            licenses.validate_review(self.summary, self.reviewed, False)

    def test_pending_issues_prevent_distribution(self):
        for status in ("REVIEW", "BLOCKED"):
            self.reviewed["inventory"]["status"] = self.summary["status"] = {"PASS": 1}
            self.reviewed["origins"]["icon.svg"]["status"] = status
            licenses.validate_review(self.summary, self.reviewed, False)
            with self.assertRaisesRegex(ValueError, "Release requires"):
                licenses.validate_review(self.summary, self.reviewed, True)
            self.reviewed["origins"]["icon.svg"]["status"] = "PASS"
            self.reviewed["inventory"]["status"] = self.summary["status"] = {status: 1}
            with self.assertRaisesRegex(ValueError, "Release requires"):
                licenses.validate_review(self.summary, self.reviewed, True)

    def test_notice_requires_known_scope_and_unchanged_evidence(self):
        title = "objc2-app-kit 0.3.1"
        decisions = {"NOTICE": {title: "approved"}}
        self.assertEqual(licenses.review_status(decisions, title, "changed"), "REVIEW")
        self.assertEqual(licenses.review_status(decisions, "objc2-app-kit 0.3.2", "approved"), "REVIEW")
        self.summary.update(components=decisions, status={"NOTICE": 1, "PASS": 1})
        self.reviewed["inventory"] = self.summary
        licenses.validate_review(self.summary, self.reviewed, True)
        decisions["NOTICE"] = {"unrelated 1.2.3": "approved"}
        with self.assertRaisesRegex(ValueError, "Undocumented"):
            licenses.validate_review(self.summary, self.reviewed, True)

    def test_binding_prose_only(self):
        data = b"//! generated\n/// Copyright 2024\n  /// SDK prose\n  pub fn call();\n"
        self.assertEqual(source.binding_source(data), data.replace(b" SDK prose", b""))

    def test_combined_and_alternative_licenses(self):
        self.assertEqual(licenses.select("MIT OR Apache-2.0"), "MIT")
        self.assertEqual(licenses.select("(MIT OR Apache-2.0) AND Unicode-3.0"),
                         "MIT AND Unicode-3.0")
        self.assertEqual(licenses.select("Apache-2.0 AND ISC"), "Apache-2.0 AND ISC")
        with self.assertRaises(ValueError):
            licenses.select("LicenseRef-Unknown OR Apache-2.0")

    def test_new_media_are_detected_outside_asset_directories(self):
        with tempfile.TemporaryDirectory() as folder, patch.object(licenses, "ROOT", Path(folder)):
            (Path(folder) / "extra.svg").write_bytes(b"image")
            (Path(folder) / "extra.woff2").write_bytes(b"font")
            self.assertEqual(set(licenses.licensed_assets()), {"extra.svg", "extra.woff2"})


class ArchiveTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.commit = "a" * 40
        self.prefix = "PulsePad-v1.0.0"
        self.file = self.root / "LICENSE"
        self.file.write_bytes(b"fixture")
        self.vendor = {"vendor/example/Cargo.toml": self.file}
        self.manifest = self.root / "review.json"
        self.manifest.write_text(json.dumps({
            "vendor": source.fingerprint(source.source_inventory(self.vendor))
        }))
        self.source = self.prefix + "-source.tar.gz"
        self.legal = self.prefix + "-licenses.tar.gz"
        self.inputs = [
            (self.legal, self.prefix + "-licenses", {"LICENSE": self.file}, {}),
            (self.source, self.prefix, {"LICENSE": self.file}, {"source-info.json": self.commit.encode()}),
        ]
        for name, prefix, files, extra in self.inputs:
            paths = files | self.vendor if name == self.source else files
            source.write_archive(self.root / name, prefix, paths, extra)

    def verify(self):
        with patch.object(source, "REVIEW", self.manifest), \
                patch.object(source, "distributions", return_value=self.inputs):
            source.verify_dir(self.root, self.commit)

    def test_requires_matching_sources_provenance_and_notices(self):
        self.verify()
        for index, item, data in [
            (0, "LICENSE", {}),
            (1, "source-info.json", {"source-info.json": b"other"}),
            (1, "extra", {"extra": b"unexpected"}),
            (1, "vendor/example/Cargo.toml", {}),
            (1, "vendor/example/Cargo.toml", {"vendor/example/Cargo.toml": b"changed"}),
        ]:
            name, prefix, files, extra = self.inputs[index]
            paths = files | self.vendor if name == self.source else files.copy()
            paths.pop(item, None)
            (self.root / name).unlink()
            source.write_archive(self.root / name, prefix, paths, extra | data)
            with self.subTest(item=item), self.assertRaises(ValueError):
                self.verify()
            (self.root / name).unlink()
            source.write_archive(self.root / name, prefix, files | self.vendor if index else files, extra)

    def test_bad_commit_and_dirty_tree(self):
        for replies in [[self.commit], [self.commit, "modified"]]:
            with patch.object(source, "output", side_effect=replies), self.assertRaises(ValueError):
                source.checkout("b" * 40 if len(replies) == 1 else self.commit, False)

    def test_paths_links_duplicates_and_metadata(self):
        target = self.root / self.source
        for name in ("../file", "/absolute", "a\\b", "a/.git/HEAD", "d:/file",
                     "linked", "duplicate", "private"):
            with tarfile.open(target, "w:gz") as archive:
                entry = tarfile.TarInfo(self.prefix + "/" + name)
                if name == "linked":
                    entry.type = tarfile.SYMTYPE
                    entry.linkname = "LICENSE"
                if name == "private":
                    entry.uname = "fixture"
                archive.addfile(entry)
                if name == "duplicate":
                    archive.addfile(entry)
            with self.subTest(name=name), self.assertRaises(ValueError):
                self.verify()

    def test_modified_compressed_stream(self):
        target = self.root / self.legal
        raw = target.read_bytes()
        for altered in [raw[:-3], raw + gzip.compress(b"extra")]:
            target.write_bytes(altered)
            with self.assertRaises((OSError, EOFError, ValueError, tarfile.TarError)):
                self.verify()


if __name__ == "__main__":
    unittest.main()
