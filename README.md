# pixelforge

Small, fast, 100% local pixel-art tool for a dark fantasy HTML Canvas game — a single Rust binary that is both an
**MCP server (stdio)** and a CLI.

- Palette-indexed sprites (`.pf.json`: readable rows of palette chars, `.` = transparent), frames x layers, anchor, animations.
- Built-in `dungeon` palette (shadow, cold stone, bone, torch fire, gold, blood, rust/wood, poison, arcane, ice, moss) + custom palettes.
- Ops: `grid`, `px`, `line`, `rect`, `ellipse`, `fill`, `dither` (bayer/checker/lines, gradients, shading only on opaque pixels),
  `clear`, `replace`, `shift`, `flip`, `symmetrize`, `outline` (with lit-side `rim`), `shadow`; live mirror x / y / xy.
- Frames: copy, hit-flash, durations, named animations.
- Import (AI images, Blender renders): background removal (border flood fill + pockets), trim, source-outline stripping,
  lightness-weighted block-majority downscale, OKLab palette quantization, optional dithering / color subset, sheet cells -> frames.
- Output: zoomed previews returned as MCP images (dungeon / checker / game background, 3x3 tiling, frame strips, pixel grid),
  numbered variant sheets with 1x/2x real-size strips, crisp indexed PNGs, atlas PNG + TexturePacker-style JSON + game manifest merge.

## Use

```
pixelforge                      # MCP server on stdio
pixelforge call <tool> '<json>' # one tool from the shell; images -> $PIXELFORGE_HOME/out/cli_*.png
```

## Configuration (kept out of git)

Paths are machine-specific, so they never live in the repo. Copy `.env.example` to `.env` (git-ignored) next to
the executable, or set the variables in the environment (they win). A `.env` in the current folder is ignored: MCP
clients start the server inside whatever project is open, and that project must not be able to widen the sandbox.

| Variable | Meaning |
|---|---|
| `PIXELFORGE_HOME` | work dir with `sprites/`, `palettes/`, `out/` (default `%LOCALAPPDATA%\pixelforge`) |
| `PIXELFORGE_ROOTS` | extra folders tools may read and write, separated like `PATH` (`;` on Windows) |

Every path a tool receives (sprite files, imported images, atlas sources, outputs, manifests) must resolve inside
the work dir or one of the roots; `..` and links cannot escape them. Only `PIXELFORGE_*` keys are read from `.env`.
Palette names must be simple (`A-Z a-z 0-9 _ -`, 1-64 chars). `sprite_delete` removes only `.pf.json` files in the
work dir's `sprites/`.

Claude Code: `claude mcp add -s user pixelforge -- <path>\pixelforge.exe` (paths from `.env` next to the exe), or add
`-e PIXELFORGE_HOME=... -e PIXELFORGE_ROOTS=...`.

Tools: `palette_list`, `palette_show`, `palette_define`, `sprite_new`, `sprite_list`, `sprite_draw`, `sprite_layers`,
`sprite_frames`, `sprite_meta`, `sprite_preview`, `sprite_show`, `sprite_copy`, `sprite_delete`, `image_import`,
`sheet_variants`, `export_png`, `atlas_pack`.

## Build

```
cargo build --release   # pure Rust, no C toolchain needed
cargo test
```

## License

MIT, see [LICENSE](LICENSE).
