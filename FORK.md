# Magnus's PhotoCraft

This is a personal version of PhotoCraft, used by one person (Magnus). It follows the original
at its own pace; see `UPSTREAM.md`.

## Rules for AI agents here

`AGENTS.md` is upstream's file and describes how the code is organised; keep it unchanged so
syncs merge cleanly. Its process rules (claims, upstream issues, RFCs, CI, pull request etiquette)
are for the storytold project, not for this repository. Here:

- Magnus is the operator and decides. Iterate fast; small direct commits are fine.
- Do not open issues or pull requests on `storytold/*` unless Magnus asks.
- GitHub Actions are switched off for this repository. Builds happen on Magnus's own computer.
- Our changes should live in as few, clearly marked places as possible (`// fork:` comments), so
  upstream syncs stay easy.
- Every sync with upstream is logged in `UPSTREAM.md`.

## Running from source (fastest way to see a change)

On Windows (PowerShell), from the repository folder:

```powershell
.\scripts\fork\dev.ps1
```

It runs `cargo run -p photocraft -- --new-instance` with the dev profile (dependencies optimised,
our crates built quickly), and its own settings folder so it never touches the installed app.
