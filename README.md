# pixelforge

[![CI](https://github.com/PawelDziubalka/pixelforge/actions/workflows/ci.yml/badge.svg)](https://github.com/PawelDziubalka/pixelforge/actions/workflows/ci.yml)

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

## Examples

Everything below is drawn by [`examples/make_examples.py`](examples/make_examples.py) through the CLI (`pixelforge call`):
16x16 sprites from palette-char rows, then `outline` (dark, with a lighter rim on the lit side) and `shadow`.
CI regenerates the images and fails if they drift from the code.

`sheet_variants`, numbered sheet with 1x/2x real-size strips:

![sword, skull, poison flask, torch](docs/img/icons.png)

`sprite_copy` with `recolor`: one flask, four potions (poison -> blood, arcane, ice):

![potion variants](docs/img/variants.png)

| `sprite_preview` with `all_frames` (animation `burn`) | `tile`: 3x3 seamless check | `grid`: pixel grid on checker |
|---|---|---|
| ![torch frames](docs/img/torch_frames.png) | ![wall tile](docs/img/wall_tiled.png) | ![flask on pixel grid](docs/img/flask_grid.png) |

`atlas_pack` output for the game: [items.png](docs/img/atlas/items.png) + [items.json](docs/img/atlas/items.json)
(TexturePacker-style frames, pivots, animations).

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

## Parallel use

Several sessions and the CLI can change the same sprite at once: each change holds a lock (`<file>.lock`, an empty file
that stays there) and the others wait up to 5 seconds. Why it works this way:
[ADR 0001](docs/adr/0001-lock-files-while-changing-them.md). If you keep sprites in git, ignore `*.pf.json.lock`.

## Build

```
cargo build --release   # pure Rust, no C toolchain needed
cargo test
python examples/make_examples.py   # regenerate docs/img after rendering changes
```

CI (GitHub Actions): `cargo fmt --check`, `clippy -D warnings`, tests on Linux and Windows, and the example images.

## License

MIT, see [LICENSE](LICENSE).
