# Open water without dark squares on NVIDIA (paired Wave64)

Branch `almost30FPS`. Status 2026-11-27, RTX 4090: **open water renders with
its light, colour and no dark blocks/squares** (shore, sand, shadow reflections
checked in game).

## The problem

Two console compute programs light the open water:

| Program | Role |
|---|---|
| `5dc3b25986622949` | open-water lighting |
| `6f225b641c5b0708` | open-water lighting |

Both are **Wave64** programs. NVIDIA hosts run 32 lanes, and D3D12 refuses the
64-lane form (`E_INVALIDARG`). What existed before:

- **no translation**: black water;
- **wave-wide form** (`VICTORY_WAVE_WIDE_ONLY`): right colour, but the
  form is an approximation of the cross-lane code, which leaves **dark
  rectangles, then (with PR #35 / #45) small dark squares** on the water;
- trustno1's build (`35c1560`) leaves the two programs out by default
  (F1 *Water light: Off (no dark block)*): no squares, but no water light.

## What the programs do that went wrong

Each program ends in a whole-wave **FP64 sum** (it starts with
`s_or_saveexec_b64 -1`):

1. every lane takes `mask ? value : 0.0` as an `f64`;
2. each 32-lane half adds itself up with a tree of `v_mov_b32` **DPP8**,
   **row_mirror** (DPP ctrl `0x140`) and **`v_permlanex16_b32`**, with
   `v_add_f64` between steps;
3. `v_readlane_b32 ... 32` adds the upper half's sum to every lane;
4. `v_readlane_b32 ... 0` gives the total.

The wave simulation (`wave.rs`) does not follow this section, so it left a
value **with no shape** and the exact form refused the program.

## The fix: the paired form, run as the console runs it

The **paired form** (fxceless/victory-fork, `paired.rs`, `paired_fp32.rs`) runs
one host thread for console lanes `n` and `n + 32` (two `LaneState`s,
`swap_lanes`, `both()`, `put_lanes`). It is exact. Four steps made it take the
two water programs:

1. **`Section::reads` in the paired form** (`646bd2e`): a `v_readlane` after a
   whole-wave section that reads one lane of a VGPR the section left.
2. **Diagnostics** (`daf2f4d`): `VICTORY_WAVE_WHY=1` dumps every whole-wave
   section (instructions, shapes, lane reads, values left, readers), and
   prints why a section has no shape.
3. **Raw sections** (`c8bc429`, `Lower::raw_section` in `lower.rs`): a
   whole-wave section that leaves a value with no shape, **and** only does
   per-half work (no `ds_*`, no `v_mbcnt`, no `v_writelane`, no EXEC write),
   is not simulated: its instructions are lowered one by one, for both lanes,
   **as the console runs them**. In the paired form, DPP and permlane lowering
   use the host lane (`WaveGetLaneIndex`) and read the current lane side, so
   inside each 32-lane half they match the console exactly, and `v_readlane`
   picks the lower or upper side (`paired_cross`).
   `VICTORY_WAVE_PAIRS_RAW=0` turns it off.
4. **`v_add_f64` lowered** (`45eabdd`, `valu_op` in `lower.rs`):
   `makeDouble` → `fadd double` → `splitDouble` (DXIL ops 101/102, sets the
   doubles flag). Registers and integer constants only, no output modifiers.
   Test: `emit::valu_tests::v_add_f64_matches_ieee754` (GPU and WARP).

Log after the fix (`victory shaders ...` with `VICTORY_WAVE_WHY=1`):

```
WAVE64-PAIRS section at 0x5d0: unshaped=true halves_only=true -> run as the console runs it
...
WAVE64-PAIRS-ONLY translated with paired Wave64      (x2, one per program)
```

## Switches

| Variable | Value | Effect |
|---|---|---|
| `VICTORY_WAVE_PAIRS_ONLY` | `5dc3b25986622949,6f225b641c5b0708` | try the paired form for these programs only (`e647ece`/`1499e0c`) |
| `VICTORY_WAVE_WIDE_ONLY` | same list | fallback: wave-wide form if the paired form refuses |
| `VICTORY_WAVE_PAIRS_FP32` | `non-ieee-rne-ftz` | FP32 behaviour of the paired form |
| `VICTORY_WAVE_WHY` | `1` | diagnostics (optional) |
| `VICTORY_WAVE_PAIRS_RAW` | `0` | turns raw sections off (default: on) |

The shader cache key includes every `VICTORY_*` value the shader crate reads:
set them **in the same shell**, then run `victory shaders <shaders.rpf>` again
before playing.

```powershell
$env:VICTORY_WAVE_WIDE_ONLY="5dc3b25986622949,6f225b641c5b0708"
$env:VICTORY_WAVE_PAIRS_ONLY="5dc3b25986622949,6f225b641c5b0708"
$env:VICTORY_WAVE_PAIRS_FP32="non-ieee-rne-ftz"
$env:VICTORY_WAVE_WHY="1"
```

## Commits (oldest first)

| Commit | What |
|---|---|
| `e647ece` | `VICTORY_WAVE_WIDE_ONLY=<hash>,...`; program name = blake3 of the container (first 16 hex) |
| `1499e0c` | paired form ported from fxceless/victory-fork `origin/main` (`paired.rs`, `paired_fp32.rs`, hooks in `lower.rs`/`mod.rs`), for `VICTORY_WAVE_PAIRS_ONLY` programs, groups of one console wave |
| `1ab523f` | trustno1-coder/VIctory-NVIDIA PR #35: hoist constant LDS accumulator inits behind an entry barrier |
| `3d17f7e` | trustno1-coder/VIctory-NVIDIA PR #45: transmission tile allocation on wave32 hosts |
| `646bd2e` | paired form takes `Section::reads` |
| `daf2f4d` | `VICTORY_WAVE_WHY` section dump in the paired form |
| `c8bc429` | raw sections (the FP64 sum run as the console runs it) |
| `45eabdd` | `v_add_f64` lowered + test |

## Porting to trustno1's build

trustno1-coder/VIctory-NVIDIA `main` (checked at `29d8dbf`) has **no paired
form** (`paired.rs`, `with_paired_lanes`, `VICTORY_WAVE_PAIRS_*` are absent).
To bring the fix there:

1. port the paired form (`1499e0c`, itself from fxceless `origin/main`);
2. apply `646bd2e`, `c8bc429`, `45eabdd` (and `daf2f4d` for diagnostics);
3. make `35c1560`'s *Water light* switch run the two programs in the paired
   form instead of leaving them out.

`git format-patch e647ece~1..45eabdd -- crates/victory-shader Cargo.lock`
gives the patches.

## Tests

`cargo test --release -p victory-shader`: everything passes except three
`emit::lds::tests` that already failed on this branch before these commits
(`atomics_are_rmw_and_require_lane_privacy`,
`multi_cluster_mixed_width_loop_phi_and_unknown_ds_refused`,
`waw_and_byte_access_and_u24_checks`).

## Still open

- some textures flicker / pixelate (streaming);
- clouds look worse than in trustno1's build;
- three effect programs still refused (`02384a60fda6f2d0`,
  `926c46bab3b86bd6`, `6b82bc7d22016cb5`);
- a face (prison warden) is sometimes wrong for a run, probably loading.
