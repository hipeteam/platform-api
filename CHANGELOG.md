# Changelog

## [1.0.1] - 2026-09-27

- Eager-load release changelogs to avoid one query per release.
- Sort releases by parsed version instead of registration time.
- Preserve omitted metadata on registration retries and prevent older releases from replacing a newer latest release.

