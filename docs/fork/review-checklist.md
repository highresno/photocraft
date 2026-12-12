# Area review checklist

For a clean-up pass over one area of `README.md`. One area per job; several jobs may run at
once, each touching only its own area's files and hook lines.

1. **Collect.** Read the area's `UPSTREAM.md` entries, its memory notes, `git log` for its files,
   and the code itself. Find every hook: `git grep -n "// fork"` in the files you find, plus
   `hr_*` files and fork crates that belong to the area.
2. **Tag.** Retag the area's `// fork:` comments as `// fork(<slug>):` and give own fork files a
   `//! fork(<slug>):` first line. Comments only; never change upstream code to tag it.
3. **Document.** Write `docs/fork/<slug>.md` from `_template.md`, complete and exact (every file,
   every hook, every saved field and preference, removal steps). Point the area's
   `UPSTREAM.md` entries to it with a line `- Area: [docs/fork/<slug>.md](docs/fork/<slug>.md)`.
4. **Check consistency** against FORK.md › Consistency rules: names through `hr_labels.rs`,
   tokens not literals, shared components from `COMPONENTS.md`, no parallel copies, files under
   ~800 lines, dead code, leftovers from removed features.
5. **Fix small things now:** bugs, crashes/panics, dead code, duplicates, and small UI tweaks
   that clearly fix something that looks or feels wrong. One noticeable change per commit, first
   line in plain English for the update popover. List every UI tweak made without asking under
   "Changed without asking" in the report.
6. **Report bigger things** in the review report the job names (design questions, larger rewrites, anything that changes how Magnus
   works): in the report, ranked, each with what is wrong, why it matters, options and a
   recommendation. Do not build them. The "Changed without asking" list goes there too.
7. **Check and push:** `cargo check -p <crates you touched>` only (no full builds in the cloud),
   `git pull --rebase origin experimental`, push to `experimental`. Set the area's "Reviewed"
   cell in `README.md` to the date.
