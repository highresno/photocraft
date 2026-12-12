# Upstream fixes and tests

Slug: `upstream-fixes` · Code tag: `fork(upstream-fixes)` · Last reviewed: 2026-12-12

## What Magnus sees

Nothing of its own: this area is the fixes Imagine took from the original PhotoCraft and the
upstream tests it switched off or adapted. In the app he sees the fixes themselves:

- **Community bug fixes** (25, 2026-12-06): fixes from unmerged community pull requests on
  storytold/photocraft (CMYK values stay as typed, Color Lookup grain, stuck progress bars, Save
  for Web in small windows, Quick Selection edges, Exposure toe, Thai word jumps...). List:
  `UPSTREAM.md` › Community bug fixes from upstream pull requests.
- **Camera Raw community fixes** (8, 2026-12-06): DNG, ORF, Canon 800D, vignette, noise
  reduction. List: `UPSTREAM.md` › Camera Raw fixes from upstream community pull requests.
- **Merged upstream fixes, round 1** (37, 2026-12-08): fixes upstream merged on its own `main`
  after v0.23.1 (Clone Stamp from another document, slow GPU start no crash, Lasso Shift/Alt,
  GIF palette, faster Gamut Warning...). Log: `UPSTREAM.md` › 2026-12-08: merged upstream fixes,
  round 1, with what was looked at and not taken.
- **Switched-off upstream tests** (no visible effect): 507 upstream interface tests carry
  `#[ignore = "fork(upstream-fixes): ..."]`. `UPSTREAM.md` › Tests.

## Why

- Magnus 2026-12-06: "take in real bug fixes others already found, so we do not hit them later".
- Magnus 2026-12-08 (Plan C): for stability, take hand-picked fixes that upstream **merged**, a few
  rounds, only when he asks; one commit per fix; when a fix collides with our code, **ours wins**
  and the fix is skipped with a note. A full merge of a release tag (Plan B) is dropped (Magnus, 2026-12-12): Imagine
  goes its own way and does not adopt upstream's new craft UI framework (#15449).
- Magnus 2026-12-06 on tests: "switch off the old ones, fix the real faults". A switched-off test
  must check UI Imagine replaced on purpose, never hide a real bug.
- His 2026-12-06 workflow rule: when asked to take things from upstream, other forks
  or other apps, first list the best fits with a line each and wait for his OK.

## How it works

- **Ported fixes** are plain upstream-style code, one commit per pull request, the PR number in
  the commit body. They carry no `// fork` tags: on a sync they are upstream's own code (round 1)
  or will be replaced by upstream's version of the same fix (community PRs).
- **Method** (cloud): the GitHub API for storytold/photocraft is not reachable from here, plain
  git is. Community PRs: `git fetch upstream '+refs/pull/*/head:refs/upr/*'`, diff each against its
  merge-base, `git apply --check` on `experimental`. Merged PRs: patch =
  `git diff <merge>^1 <merge>` without docs, `git apply --index` else `-3`; PRs after ~#13400
  need the path remap `crates/engine-core/src/` → `crates/engine/src/` (upstream split the engine).
  Upstream test helper `crate::session()` does not exist here: use `crate::Session::new()`.
- **Where to continue**: community PRs reviewed up to ~#20600; merged PRs reviewed up to #22005.
  Full grouped list of the 715 merged PRs since v0.23.1:
  `/mnt/project-files/upstream/upstream-prs-siden-v0.23.1.md` (project files, not in the repo);
  round 1 proposal: `/mnt/project-files/upstream/runde1-forslag.md`.
- **Switched-off tests**: an `#[ignore = "fork(upstream-fixes): <reason>"]` on the upstream test.
  The generic reason "checks upstream UI that Photo replaced or changed on purpose (2026-12-06
  audit, UPSTREAM.md › Tests)" is left on ~315 tests in the smaller files; the 10 biggest files
  were gone through on 2026-12-12 and every ignore left there says its own reason (CJK font,
  GPU adapter, geometry to re-measure, Move drag in the harness). "needs fonts or a GPU adapter
  the cloud test machine lacks (2026-12-06 audit)" stays on ~11 tests elsewhere. Tests of one
  specific feature name that feature's area too (`fork(upstream-fixes, shell)`,
  `fork(upstream-fixes, live-effects)`). Other areas own a few of their own
  (`fork(menus-prompts)`: 3 crop task bar tests; `fork(live-effects)`: 1 convert profile test).
- **Adapted tests**: where Imagine changes behaviour on purpose and the test still guards
  something, the upstream test is changed to the new behaviour with a
  `// fork(upstream-fixes, <area>):` comment, rather than ignored.
- **Engine test switches** that let upstream's filter tests run without Live Effects
  (`fx_layer_cmds::upstream_filters_for_test`, `live_adjustments_for_test`) belong to
  [live-effects](live-effects.md).

## Files

- **Own files**: none in the code. `UPSTREAM.md` (the sync procedure, the per-change log, the
  community/Camera Raw lists and the round logs) is shared by every area; this area owns its
  "How to sync", "Tests", "Community bug fixes", "Camera Raw fixes" and the sync log entries.
- **Hook points in upstream files** (`git grep -n "fork(upstream-fixes"`):
  - 507 `#[ignore = "fork(upstream-fixes...)"]` attributes in 149 files, all in
    `crates/ui-egui` (largest: `prefs/prefs_ui/tests.rs` 30, `smart_svg_ui/tests.rs` 26,
    `tools/vector_ui/paint_tests.rs` 23, `dialogs/rasterize_prompt/tests.rs` 15,
    `dialogs/new_doc_ui/tests.rs` 15).
  - Adapted upstream tests (comment on the changed line):
    `crates/engine/src/cmd/adjust_cmds/tests.rs` (Adjustments are live Effects),
    `crates/engine/src/cmd/image_cmds/duplicate_history_tests.rs` (#14680 hand-port, first state
    name), `crates/engine/src/tests.rs` (last layer replaced by an empty one),
    `crates/engine/tests/it/atn_color_lookup.rs` (#9214 dither on deep documents),
    `crates/engine/tests/vector_paste_options.rs` (several shapes paste as one layer),
    `crates/compose/src/advanced_tests.rs` (`inside_stroke` switches off Ignore Artboard Edges),
    `crates/ui-egui/src/dock/tests.rs` (Tab is Focus Mode),
    `crates/ui-egui/src/input/shortcut_dispatch/tests.rs` (Properties Opacity, F fits),
    `crates/ui-egui/src/jobs_ui/tests.rs` (tab node listed twice),
    `crates/ui-egui/src/layers_empty_area_menu_tests.rs` (Thumbnails submenu),
    `crates/ui-egui/src/mixer_cursor_tests.rs` (Eyedropper pointer),
    `crates/ui-egui/src/move_target_default_tests.rs` (Move picks groups),
    `crates/ui-egui/src/panels/actions/tests.rs` (live Invert saved to PNG),
    `crates/ui-egui/src/panels/mask_thumbs_ui/tests.rs` (trash deletes without asking, thumbnail
    fills the square).
  - Ported fixes: no tags; find them with `git log --grep '#<number>'` or the lists in
    `UPSTREAM.md`. Camera Raw: `crates/raw`, `crates/algo/src/camera_raw*`,
    `crates/ui-egui/src/dialogs/camera_raw*`.
- **Data and settings**: none. Git refs: tag `stable-20261208-1958` (old `main` before round 1).
- **Shared maps**: none (no names, no components).

## Depends on / used by

Every other area: an area that changes upstream UI on purpose switches off or adapts the upstream
tests it breaks, here. [live-effects](live-effects.md) owns the engine test switches.
[artboards](artboards.md)/[live-effects](live-effects.md) own Ignore Artboard Edges, which the
compose test helper turns off. Removing this area breaks nothing in the app.

## Removing it entirely

- Fixes: revert the commits listed in `UPSTREAM.md` (one per PR; `git log --grep '#<n>'`), or
  simply take upstream's version on the next full sync. Not recommended: they are bug fixes.
- Tests: delete the `#[ignore = "fork(upstream-fixes...)"]` lines and revert the adapted test
  lines to upstream (`git diff 45066c482 -- <file>`); the UI tests for replaced UI will then
  fail, because the UI they check is gone. Then `git grep "fork(upstream-fixes"` returns nothing.

## Building on it

- **A new round of upstream fixes** (only when Magnus asks): list the candidates with one line
  each, wait for his OK, then port one commit per PR with a plain-English first line and the PR
  number in the body. Start after #22005 (merged) or ~#20600 (community). Log the round in
  `UPSTREAM.md` (taken, hand-ported, looked at and not taken, why) and update "where to continue"
  here. Flag any big upstream architecture change to him first.
- **A fork change that breaks an upstream test**: if the test still guards something, change the
  expectation and tag the line `// fork(upstream-fixes, <area>): why`; if it checks UI that is
  gone or replaced, ignore it with `#[ignore = "fork(upstream-fixes, <area>): what replaced it
  (UPSTREAM.md › <entry>)"]`. Never ignore a test that shows a real fault: fix the fault.
- **New upstream tests that fail after a port or sync**: check for a real fault first.
- Test helpers that upstream has and we lack (`crate::session()`): adapt the test, don't add the
  helper.

## On upstream sync

- Community and Camera Raw fixes: if upstream merged the same PR or fixed the bug its own way,
  take upstream's and drop ours. Upstream moved Camera Raw to craft-libs (`craft_develop`); check
  each listed fix exists there before dropping it, or ask Magnus.
- Round 1 fixes are upstream's own merged code and merge cleanly by meaning (by path they may
  conflict because of the engine split).
- Ignored tests: upstream changes to them merge as usual; if upstream deletes one, drop it.

## Known weaknesses

- ~315 upstream UI tests in the smaller files still carry the one generic reason, so nobody can
  tell per test which fork change replaced it (the next files to go through: vector_ui/tests,
  smart_filter_rows, file_dialog, shape_dialog, transform_controls_pointer, props_layout…).
- ~25 tests need a CJK font or a GPU the cloud lacks, although they could run on Magnus's PC.
- 8 Layer transfer tests: a Move-tool press on the canvas starts no drag in the test harness;
  whether dragging from the canvas onto another tab still works in the app is unchecked.
- The Vector-style shape box's turn zone (`rotate_hit`) needs Path Selection, which shows no box
  in Imagine, so that code can't run (the Move tool turns shapes instead).
- 68 UI lib tests failed on 2026-12-12 in files this area didn't touch (blend dropdowns, menus,
  shortcuts, mask thumbnails, layer % sliders…), from fork changes since 2026-12-06.
- Full sync is far behind (v0.23.1; upstream v0.24.3+, ~457 conflicting files at #22005), so each
  round of fixes gets harder to port as upstream's code moves on.
- `compose` `advanced_tests::layer_mask_hides_effects` failed from 2026-12-08 to 2026-12-12
  (Ignore Artboard Edges default); fixed 2026-12-12. Nothing runs the full test suites regularly
  (GitHub Actions are off), so such failures stay until a verification thread finds them.

## History

- 2026-12-04: base v0.23.1.
- 2026-12-06: 25 community fixes and 8 Camera Raw community fixes ported; 504 upstream UI tests
  switched off in the audit.
- 2026-12-08: merged upstream fixes round 1 (37 commits, up to `9ecb437dc`); `main` set to
  `experimental` first (tag `stable-20261208-1958`).
- 2026-12-12: area review: ignore reasons and adapted-test comments tagged `fork(upstream-fixes)`,
  compose stroke test fixed, wrong "upstream titles" in the community lists corrected.
- 2026-12-12: the 10 biggest switched-off test files gone through (179 ignores → 31 with their
  own reasons, 27 tests of gone UI deleted, the rest adapted); UPSTREAM.md › Tests.
- 2026-12-12 (J9): the 64 UI tests failing after fork changes since 12-06 fixed: 5 app faults
  fixed, the rest adapted to Imagine's behaviour; none ignored or deleted (UPSTREAM.md › Tests).
