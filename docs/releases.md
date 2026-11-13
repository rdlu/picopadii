---
title: "Releases"
weight: 6
---

Each release of picopadii: one version for the firmware and every crate
(year.week, [decisions 2026-11-13](decisions.md)), the commit, the
control channel's version, and what changed. A release is a local tag
`vYYYY.W`. The steps are in `.claude/skills/release/SKILL.md`.

## 2026.46 (to cut)

After the soak S3 passes ([M6 rounds](m6-rounds.md)). The notes come
from `git log` since the first commit: the version `2026.44.0` and the
channel `2.0` were never changed before this release.

- The library crates are renamed from `pad-*` to `padii-*` (for
  example `pad-proto` is now `padii-proto`;
  [decisions 2026-11-13](decisions.md#2026-11-13)). gamepadii changes
  its imports and its `[dependencies]`. The wire does not change.
