# ADR 0001: Lock a file while changing it

- Status: accepted
- Date: 2026-12-30

## Context

Every tool that changes a sprite reads the file, changes it in memory and writes it back. Two calls at the same time can
both read the old version, and the one that saves last erases the other one's work, sometimes without any error.
The atlas manifest and custom palettes are changed the same way.

Measured with 16 parallel `sprite_draw` calls, each setting one pixel of the same sprite, before the change:

| Calls come from | Pixels left, 5 runs |
|---|---|
| one MCP server | 8 to 14 of 16 |
| 16 separate processes | 9 to 16 of 16 |

Agents are often orchestrated in several sessions, and each session starts its own server. Two of them changing the same
sprite is rare, but it can happen.

## Decision

Take an exclusive lock on `<file>.lock`, next to the file, for the whole read-change-write. Wait up to 5 seconds, then
return an error that says nothing was changed.

## Why

- **A lost pixel is worse than more code.** The drawing is the result; the caller believes it was saved.
- **It covers every case:** one session, several sessions and the CLI.
- **The cost is paid only when there is something to lose.** Without a conflict nobody waits. The files are small, so
  waiting is short and a time limit is reasonable: 16 parallel draws finish in about 6 ms on a 16x16 sprite and in about
  150 ms on 8 frames of 512x512, the largest size.
- **A crash doesn't leave the sprite locked.** This is an operating system lock on an open file, not a "the file exists, so
  it's taken" convention. The system releases it when the process ends, even if it was killed, so nobody has to unlock
  anything by hand. The empty `.lock` file stays, but its presence means nothing. The time limit is for a different case: a
  process that is alive but stuck. The sprite itself stays whole, because saving writes a temporary file and renames it.

## Options not chosen

- **Lock inside the process (mutex per sprite).** The simplest, but a second session or the CLI would still overwrite.
- **Version number in the sprite.** The only option that tells the model it is drawing on an outdated picture. But the
  model has to pass the version and retry, which costs tokens, and "check, then save" needs a lock anyway.
- **Only a rule in the tool description** ("send all operations in one call"). No code, but a model can ignore it and the
  loss stays silent.

## Consequences

- Empty `.lock` files stay next to sprites, custom palettes and the manifest. They are never deleted, because deleting one
  while another process waits on it would let two writers in. Add `*.pf.json.lock` to `.gitignore` where
  sprites are kept in git.
- The lock keeps every change but not their order: if two calls set the same pixel, the later one wins.
- The model isn't told that somebody else changed the sprite in the meantime. If that becomes a problem, a version number
  can be added on top of the lock.
- Not covered: exported PNGs and atlas images. They are generated from the sprites, so they can be made again.
- Locks may not work on some network drives. The work dir is meant to be local.
