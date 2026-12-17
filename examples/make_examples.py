#!/usr/bin/env python3
"""Draws the README example sprites with the pixelforge CLI and writes the images to docs/img/.

    cargo build --release
    python examples/make_examples.py [path/to/pixelforge]

Standard library only. The work dir is a fresh examples/work/ (git-ignored), so the script never touches your own
sprites. CI runs it as an end-to-end smoke test of the CLI.
"""

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
WORK = REPO / "examples" / "work"
IMG = REPO / "docs" / "img"
EXE = Path(sys.argv[1]) if len(sys.argv) > 1 else REPO / "target" / "release" / ("pixelforge.exe" if os.name == "nt" else "pixelforge")


def call(tool, **args):
    env = dict(os.environ, PIXELFORGE_HOME=str(WORK), PIXELFORGE_ROOTS=str(IMG))
    r = subprocess.run([str(EXE), "call", tool, json.dumps(args)], env=env, capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit(f"pixelforge call {tool} failed:\n{r.stdout}{r.stderr}")
    return r.stdout


def img(name):
    return str(IMG / name)


def finish(sprite):
    """Dark outline with a lighter rim on the lit side, then a soft drop shadow."""
    call("sprite_draw", sprite=sprite, preview=False, ops=[{"op": "outline", "c": "0", "rim": "3"}, {"op": "shadow"}])


# --- poison flask + recolored variants -------------------------------------------------------------------------
FLASK = [
    "................",
    "......wnnw......",
    "......nUUn......",
    ".....356653.....",
    "......4PP4......",
    "......4PP4......",
    ".....4PVVP4.....",
    "....4PvVVvP4....",
    "...4PvvVVvvP4...",
    "...4PvvvvvvP4...",
    "...4PPvvvvPP4...",
    "...4pPPvvPPp4...",
    "...4ppPPPPpp4...",
    "....4pppppp4....",
    ".....444444.....",
    "................",
]

# --- sword ------------------------------------------------------------------------------------------------------
SWORD = [
    "................",
    ".......65.......",
    "......6654......",
    "......6654......",
    "......6654......",
    "......665d......",
    "......66dB......",
    "......6654......",
    "......6654......",
    "......6654......",
    "...hhhGGGGGGg...",
    "....gggGGggg....",
    ".......nw.......",
    ".......Un.......",
    ".......nw.......",
    "......hGGg......",
]

# --- skull ------------------------------------------------------------------------------------------------------
SKULL = [
    "................",
    "................",
    ".....777777.....",
    "....78888887....",
    "...7888888887...",
    "...7888888877...",
    "...7811881177...",
    "...7810881077...",
    "...7711771177...",
    "....77788777....",
    ".....778877.....",
    ".....717177.....",
    ".....777777.....",
    "......7177......",
    "................",
    "................",
]

# --- torch: shared handle, three flame frames -------------------------------------------------------------------
HANDLE = [
    "......wuUuw.....",
    ".......wnU......",
    ".......wn.......",
    ".......wn.......",
    ".......wn.......",
    ".......wn.......",
    ".......ww.......",
]
FLAMES = [
    [
        "................",
        "........o.......",
        ".......oyo......",
        "......oyYyo.....",
        "......yYWYy.....",
        "......yYWYyo....",
        ".....oyYWWYyo...",
        "......oyYYyo....",
        ".......oyyo.....",
    ],
    [
        ".......o........",
        ".......oo.......",
        "......oyyo......",
        ".....oyYYyo.....",
        ".....yYWWYy.....",
        "......yYWYyo....",
        ".....oyYWWYyo...",
        "......oyYYyo....",
        ".......oyyo.....",
    ],
    [
        "................",
        "................",
        ".........o......",
        "........oyo.....",
        ".......oyYyo....",
        "......oyYWYy....",
        ".....oyYWWYyo...",
        "......oyYYyo....",
        ".......oyyo.....",
    ],
]

# --- dungeon wall tile (seamless) -------------------------------------------------------------------------------
WALL = [
    "3444444443444444",
    "4555545543455554",
    "4544444443454444",
    "4444444443444444",
    "4444434443444434",
    "3333333333333333",
    "4444443444444443",
    "5554543455455543",
    "4444443444444443",
    "4434443444444443",
    "4444443444443443",
    "3333333333333333",
    "4443444444444443",
    "5543455554555543",
    "4443444444444443",
    "3333333333333333",
]


def main():
    if not EXE.exists():
        sys.exit(f"{EXE} not found: run `cargo build --release` first or pass the binary path")
    shutil.rmtree(WORK, ignore_errors=True)
    WORK.mkdir(parents=True)
    IMG.mkdir(parents=True, exist_ok=True)

    for name, rows in [("poison_flask", FLASK), ("sword", SWORD), ("skull", SKULL)]:
        call("sprite_new", name=name, w=16, h=16)
        call("sprite_draw", sprite=name, preview=False, ops=[{"op": "grid", "rows": rows}])
    call("sprite_draw", sprite="poison_flask", preview=False, ops=[{"op": "px", "c": "9", "points": [[5, 8], [5, 9]]}])
    for name in ["poison_flask", "sword", "skull"]:
        finish(name)

    potions = {
        "blood_flask": [["p", "b"], ["P", "B"], ["v", "d"], ["V", "D"]],
        "arcane_flask": [["p", "m"], ["P", "M"], ["v", "q"], ["V", "q"]],
        "ice_flask": [["p", "i"], ["P", "I"], ["v", "j"], ["V", "9"]],
    }
    for name, pairs in potions.items():
        call("sprite_copy", **{"from": "poison_flask", "to": name, "recolor": pairs})

    call("sprite_new", name="torch", w=16, h=16)
    for i, flame in enumerate(FLAMES):
        if i:
            call("sprite_frames", sprite="torch", action="add", preview=False)
            call("sprite_draw", sprite="torch", frame=i, preview=False, ops=[{"op": "clear"}])
        call("sprite_draw", sprite="torch", frame=i, preview=False,
             ops=[{"op": "grid", "rows": flame}, {"op": "grid", "y": 9, "rows": HANDLE}])
    call("sprite_frames", sprite="torch", action="anim", anim="burn", frames=[0, 1, 2, 1], preview=False)
    finish("torch")

    call("sprite_new", name="wall", w=16, h=16)
    call("sprite_draw", sprite="wall", preview=False, ops=[{"op": "grid", "rows": WALL}])

    # images for the README
    call("sheet_variants", items=["poison_flask", "blood_flask", "arcane_flask", "ice_flask"], out=img("variants.png"))
    call("sheet_variants", items=["sword", "skull", "poison_flask", "torch"], out=img("icons.png"))
    call("sprite_preview", sprite="torch", all_frames=True, scale=8, save=img("torch_frames.png"))
    call("sprite_preview", sprite="wall", tile=True, scale=6, save=img("wall_tiled.png"))
    call("sprite_preview", sprite="poison_flask", grid=True, scale=16, bg="checker", save=img("flask_grid.png"))
    call("atlas_pack", atlas="items", out_dir=img("atlas"),
         sources=["sword", "skull", "torch", "wall", "poison_flask", "blood_flask", "arcane_flask", "ice_flask"])
    call("export_png", sprite="torch", out=img("atlas/torch_strip.png"), strip=True)

    for p in sorted(IMG.rglob("*")):
        if p.is_file():
            print(p.relative_to(REPO).as_posix(), p.stat().st_size)


if __name__ == "__main__":
    main()
