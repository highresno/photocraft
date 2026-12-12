# PhotoCraft app icon

<!-- fork(updater): Magnus's own branding. Keep this icon when syncing with upstream, even if upstream
changes its icon. -->

**Aperture**: six camera-aperture blades around an open centre, on a soft lavender tile. It is
the first of a family of icons in the same style for Magnus's apps (photo, vector, motion,
video, audio): a round mark, three shades of one colour, thin tile-coloured cuts between the
parts.

## Palette

| Colour | Hex | Used for |
|---|---|---|
| Tile | `#F4F2FF` | background and the cuts between blades |
| Blade dark | `#4B3FD6` | blades 1 and 4 |
| Blade mid | `#6457E8` | blades 2 and 5 |
| Blade light | `#7D72F0` | blades 3 and 6 |

## Geometry

A 512-unit tile (`viewBox="0 0 512 512"`), rounded square with `rx=112`, no border. The blades
are clipped to a circle of radius 160 at the centre. The macOS renders pad it onto Apple's
824/1024 icon grid; the Windows and Linux renders use the whole tile.

## Provenance

Original artwork drawn for this project as code-generated SVG (2026-12-04). No third-party
material. License: see `LICENSE.txt`.

## Files

- `photocraft.svg`: canonical master.
- `photocraft-small.svg`: same artwork (the master is already small); also the hicolor scalable icon.
- `photocraft-1024.png`: 1024 px render on the macOS grid.
- `photocraft.icns`: macOS bundle icon (`CFBundleIconFile`).
- `photocraft.ico`: Windows icon, 16–256 px, embedded in the `.exe` by `apps/photocraft/build.rs`.
- `hicolor/<size>/apps/ai.storyteller.photocraft.png` (16–512) and `hicolor/scalable/...svg`:
  Linux icon theme.

The app also sets the window icon and Wayland app ID at runtime (`apps/photocraft/src/app_icon.rs`,
`main.rs`). On Windows the taskbar shows the icon of the Start Menu shortcut that launches the
exe, so the MSI's `<Icon Id>` keeps the `.exe` extension (ICE50); `app_icon.rs` documents the
details and tests the `.ico` sizes and the WiX icon references.

## Regenerate

Replace `photocraft.svg` (and `photocraft-small.svg`), then run `packaging/icons.sh`. It needs
`resvg`, plus `iconutil` on macOS; the `.ico` is packed by `cargo xtask ico`.
