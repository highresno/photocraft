# <Area name>

Slug: `<slug>` · Code tag: `fork(<slug>)` · Last reviewed: <YYYY-MM-DD>

## What Magnus sees

Short plain-English description of each feature in the area, as it works in the app today
(menus, panels, shortcuts, defaults). One bullet per feature, linking its `UPSTREAM.md` entry.

## Why

The intent to protect, in Magnus's words where we have them (with dates). What must keep
working through any refactor or upstream sync.

## How it works

The design in a few paragraphs: data model (doc fields, saved file fields), commands (ids),
engine/compose/UI pieces, and how they talk. Name the one place each rule lives.

## Files

Every file the area owns or touches. Keep this exact.

- **Own files** (delete on removal): `path` - what it is.
- **Hook points in upstream files** (`git grep -n "fork(<slug>)"`): `path` - what the hook does.
- **Data and settings**: doc fields, `.pcraft` manifest fields (`#[serde(default)]`), preference
  keys, files on disk, models or downloads.
- **Shared maps**: rows in `hr_labels.rs` (FEATURES), `GLOSSARY.md`, `COMPONENTS.md`.

## Depends on / used by

Other areas this one needs, and areas that build on it (link their docs). Removing this area
breaks: ...

## Removing it entirely

Step-by-step: what to delete, which hook lines to revert to upstream, which doc/manifest fields
to keep (so old files still open) or drop, preferences to clean up, and what to check after
(`cargo check -p ...`, `git grep "fork(<slug>)"` returns nothing).

## Building on it

How a future change should extend the area: where new code goes, which shared pieces to reuse,
what not to duplicate, which tests guard it, and what to update in this file, `UPSTREAM.md`,
`GLOSSARY.md`, `COMPONENTS.md` and `hr_labels.rs` in the same commit.

## On upstream sync

What to watch when upstream changes the same files (from the `UPSTREAM.md` entries' "On sync").

## Known weaknesses

Open issues, limits and risks, each with a one-line reason. Bigger items also go in the review
report for Magnus.

## History

- <YYYY-MM-DD>: <what changed> (`<commit>`).
