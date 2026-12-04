# Upstream sync log

This repository (`highresno/photocraft`) is Magnus's own version of PhotoCraft. It is **not** a
GitHub fork: it carries the full history of the original, and the original is a git remote.

| | |
|---|---|
| Original (upstream) | https://github.com/storytold/photocraft |
| Remote name | `upstream` |
| Base release | **v0.23.1** (`45066c48292e92229ada3459a83453439514c83d`, 2026-11-11) |
| Currently synced to | **v0.23.1** |

## Branches

- `main`: the version Magnus uses every day. Releases from here are the **main** update channel.
- `experimental`: try-outs. Releases from here are the **experimental** update channel
  (GitHub prereleases). Good changes are merged into `main`.
- `upstream-sync/<tag>`: a temporary branch for one sync (see below).

## How to sync with the original (procedure for an AI)

Upstream lands hundreds of commits a day, mostly from bots. **Sync by release tag, not by single
PRs**, unless Magnus asks for one specific upstream PR.

1. `git remote add upstream https://github.com/storytold/photocraft` (if missing), then
   `git fetch upstream --tags`.
2. Pick the target: the newest stable tag (`vX.Y.Z`, no `-rc`, no `-nightly`) newer than
   "Currently synced to", unless Magnus names another tag.
3. `git switch -c upstream-sync/<tag> main` and `git merge <tag>`.
4. Resolve conflicts. Rules:
   - Our own features (listed under "Our changes" below) must keep working.
   - Our update mechanism must keep pointing at `highresno/photocraft`, never at storytold's
     releases or the ArtCraft catalog (see `FORK.md`).
   - Otherwise prefer upstream's version.
5. Build and test: `cargo build -p photocraft` and `cargo test -p photocraft-ui-egui updates`
   at least; run the app and check it starts.
6. Append an entry to the log below: tag, commit, date, what was taken, what was skipped or
   reverted and why, conflicts and how they were resolved. Update "Currently synced to".
7. Merge the sync branch into `experimental` first. After Magnus has tried it, into `main`.

To take a single upstream PR instead: `git cherry-pick -m 1 <merge-commit>` (or the PR's commits)
onto a branch, and log it as "cherry-pick" with the PR number.

## Our changes

Features that exist only here (keep this list current; an AI syncing must protect them):

- The update button and channels (Stable = `main`, Experimental = `experimental`), local
  incremental builds, crash rollback. See FORK.md › Updates. Files: `crates/ui-egui/src/hr_update/`,
  `apps/photocraft-hr/`, `[profile.hr]` in `Cargo.toml`, and every `// fork:` line. The original
  updater stays switched off (`check_updates: None` in `apps/photocraft/src/services.rs`); if
  upstream reworks its updater, keep it off and keep ours plugged in.
- Fork tooling: `scripts/fork/` (setup.ps1, dev.ps1), `FORK.md`, this file, `CLAUDE.md`
  (upstream has a `CLAUDE.md` that only says `@AGENTS.md`; keep ours, which includes both).

## Log

Newest first.

### 2026-12-04: base v0.23.1

- Created this repository from upstream tag `v0.23.1` (`45066c482`), full history.
- Nothing skipped.
