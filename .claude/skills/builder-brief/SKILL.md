---
name: builder-brief
description: The standard frame for a builder subagent in picopadii - worktree setup, hardware ban, commit rules, gates, docs and report. Use when you delegate an implementation task to an Agent with worktree isolation.
---

# Brief a builder

Spawn the builder with `isolation: "worktree"` and run it in the
background. Put the task first (the goal, the owner's words, the files
to read, what is already ruled out), then this frame:

```
Frame:
- First bring your worktree to the tip of main: `git reset --hard main`
  if your worktree has no commits of its own.
- Do not flash. Do not run padctl or any `pad:*` mise task: they talk to
  the real pad. Hardware results come from the manager's round.
- End each commit message with
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Never add a
  Claude-Session trailer.
- Read CLAUDE.md (rules, gotchas, style). Shared crates (padii-proto,
  padii-config, padii-boards, padii-core, padii-client, padii-screen, padii-lights)
  never name the firmware or paths.
- Before you report: `mise run check:changed` passes in your worktree
  (the changed crates and their users; the RP2040 firmware if it is
  affected; clippy runs with -D warnings: closures that only call a
  method fail). The full gates run only at a milestone.
- Docs in the same change: the design page, a decisions.md entry for an
  owner decision, and a round in docs/maintenance-rounds.md (or the current
  milestone's rounds page) with sizes and the owner's test steps as a
  table: step id, what to do, what to expect.
- A wire change (config field, code, fixture in a shared crate): follow
  the wire-change checklist in .claude/skills/wire-change/SKILL.md.
- Report briefly: commits, what changed, tests added, sizes, what is
  uncertain, and what gamepadii must know.
```

When it reports: rebase its branch on `main`, merge with `--ff-only`,
run `python3 -I tools/check-changed.py --base <main before the merge>`
on `main` (the lints can catch its tests), then remove
the worktree and the branch. Each step as its own command.
