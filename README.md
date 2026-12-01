# VIctory on NVIDIA: steady 30 fps, open water, underwater and near sand fixed, clouds and light

A compatibility layer that runs the Xbox Series build of GTA VI (1.0.2.1) on Windows, here
tuned for NVIDIA cards (RTX 4090, Windows 11). **This repository contains no game files.**
You need your own copy of the game.

## Where this comes from

- The base is **[Proudnoob4/VIctory-NVIDIA](https://github.com/Proudnoob4/VIctory-NVIDIA)**
  (branch `nvidia-hybrid-v2`, `a623167`), itself built on
  **[trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)**.
  It was chosen because it is smoother and more stable, thanks to its **precompiled shaders
  and pipelines** (`victory shaders`, `victory warm --used`, the pipeline book).
- On top of it, ported from **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**:
  the **paired Wave64 form** (exact console Wave64 on 32-lane NVIDIA waves) and the corner
  FPS box; and pull requests of trustno1-coder/VIctory-NVIDIA and fxceless/victory-fork
  (listed below).
- `main` holds all of it. It went in two steps: `almost30FPS` (water, clouds, light, texture
  streaming, 2026-11-27), then `Optimizations` (ports of pull requests, the new light
  stand-in, underwater; [below](#optimizations-2026-11-28-branch-optimizations)), merged into
  `main` on 2026-11-28.

## What is improved here

Everything below was checked in game on an RTX 4090 (Windows 11), run by run, on the same
route: the opening cutscenes, the bar, the boat chase, the open sea and a dive. Each change
is kept only if a run showed it does no harm.

**Frame rate and pacing**
- **A steady 30 fps lock** (about 28 fps measured at the busiest moments). The 99th
  percentile of frame times went from 62.7 ms down to 51-55 ms.
- **Precompiled shaders and pipelines** (`victory shaders`, `victory warm --used`, the
  pipeline book): almost no pipeline is built in game, so there are no compile stops after
  the first run.
- **No more sound gaps.** Uncapped, the sound dropped out for a few seconds after the Donnie
  cutscene; it does not at 30 fps.
- **Pipelines and memory** (trustno1 #81, #243, #315, #340, #55; fxceless #1442):
  - the pipeline library is not saved mid-burst;
  - a compute dispatch waits for its pipeline instead of being dropped;
  - memory is swept every 15 s;
  - physical page numbers are given out again before they overflow.
- **Texture streaming** (trustno1 #168 values): about half as many textures due per frame.

**Water**
- **Open water** has its colour and light, **without the dark squares**. Its two lighting
  programs run in the exact *paired* Wave64 form (`raw_section` and `v_add_f64` in the
  translator).
- **Underwater was black** (only flares). Now:
  - the four effect programs the card refused in every run all run;
  - the two underwater lighting programs take the exact paired form;
  - the view is a green haze lit from the surface, the sea floor is back, and there is no
    black horizon when diving nor plants left behind on screen (runs O24 to O26).
- **The water is see-through from above again**: in the opening cutscene the sand and the
  bottom show through it, as on the console (run O27). The water was never the cause. The
  ground under it was not drawn:
  - that terrain is drawn by indirect mesh dispatches, and the console gives only their X
    (`(1593, 0, 0)`);
  - we passed the zeros on, so D3D12 drew nothing;
  - with trustno1 #996 it runs as `(X, 1, 1)`, and the seabed, the beaches and the sand
    banks are drawn.
- **That ground has its own texture, not one tile repeated in strips.** Its page table is
  written and read only through views picked by index, so no list names it, and its host
  copy was never made. Its slot read as a null view.
  - trustno1 #1183: textures written through unordered access alone get their host copies
    as soon as their views are written into a view heap.
  - `VICTORY_UNORDERED_NOW_KB=262144` in `ligne-proud.txt` (run O28) lifts the PR's 1 MiB
    limit, so the big ones are made from the start too. Without it, the ground loaded
    first, at the starting spot, kept missing parts. This costs about 110 MB of card
    memory and no frame rate (27.5 fps).
- **Shader cache**: a program named in `VICTORY_WAVE_WIDE_ONLY` or `VICTORY_WAVE_PAIRS_ONLY`
  gets a key of its own, so changing those lists translates only the programs named.

**Light and clouds**
- **Indirect light**:
  - the title's own indirect light, broken without rays, is replaced by a stand-in
    (`ambient.rs`);
  - the black smears in shadow on the banknotes, the boat hull and skin are mostly gone;
  - `VICTORY_AMBIENT_MATCH=2` gives dark scenes back some of the title's own brightness,
    as one slow gain for the whole picture.
- **Clouds** keep their volume (`VICTORY_AMBIENT_MARCH=0`).
- **Glossy reflections** are capped (`REFLECT=0.65`): no more trails.

**Faces and textures**
- **Faces right in the bar**:
  - title textures go up on the list's prelude, and are checked again at submission
    (trustno1 `91df493e`, #33);
  - textures the title paints unnoticed are looked at every few frames
    (`VICTORY_RECHECK_HOT=1`);
  - the result: the baby, Lucia and the dog, and the warden are right.
- **Shadows on Cal's face** are right, thanks to the NaN scrub on typed buffer stores
  (trustno1 #15).
- **The warden's pink/violet striped face is gone**: placed views (trustno1 #58), plus
  console texture formats 189-191 (#225).
- Donnie's spots, the knife and the whale statue now have their right textures.

What is not right yet: [Still open](#still-open).

## How we run it

**Console profile: Xbox Series X** (no `--console` option: Series X is the default).
Proudnoob4's `scripts\play-nvidia.ps1` and the `scripts\play-S-*.ps1` scripts start the
Series S profile; we do not use them.

- The world is drawn at **2/3 of the Series X output**, about 2560x1440
  (`VICTORY_RENDER_SCALE=0.6667`, the most the title accepts, see
  [Tried and dropped](#tried-and-dropped)), then brought to the output by **the title's own
  temporal upscaler** (`VICTORY_OWN_UPSCALER=1`).
- **30 fps lock** (`VICTORY_TARGET_FPS=30`). Uncapped (`uncapped`, runs O11-O18) gave about
  37 to 50 fps on an RTX 4090, but the sound went missing for a few seconds after the Donnie
  cutscene, several times (O18); at 30 it did not (O19). A cap between the two (45, 60) is
  still to try.
- **The stand-in raised to the title's mean** (`VICTORY_AMBIENT_MATCH=2`, run O23): one slow
  gain for the whole image, never below 1 nor above 2, so dark scenes get some of the
  title's light back without its smears; the bills lost their black pixels.
- Rays: every ray misses (`VICTORY_BVH_MISS=1`: the title's ray-tracing structure builder
  cannot run on NVIDIA), and `ligne-proud.txt` leaves out the ~1,060 ray-traced programs
  (`VICTORY_SKIP_PIPELINES`, from `scripts\rt_off_hashes.txt`). `ligne-eau.txt` adds the
  heat-haze program to that list (`+=`, since `f36877d2`: before, it replaced the list, see
  [Stability](#stability-2026-11-30-to-12-01-runs-o118-o125)).
- **Everything the card writes comes back to the title** (`VICTORY_LAZY_COPYBACK=0`,
  `VICTORY_LAND_SKIP=0`, run O119): with the two shortcuts on, the game froze at the
  binoculars.

From the repository folder, everything in **one** PowerShell window, in this order
(`ligne-eau.txt` overrides some values of `ligne-proud.txt`):

```powershell
$env:CARGO_HOME="C:\cargo"; cargo build --release -p victory
Invoke-Expression (Get-Content .\ligne-proud.txt -Raw)
Invoke-Expression (Get-Content .\ligne-eau.txt -Raw)
target\release\victory.exe shaders "<game folder>\shaders.rpf" 2> shaders.log
target\release\victory.exe warm --used 2> warm.log
target\release\victory.exe run "<game folder>\game_scarlett_master.exe" --execute 2> victory.log
```

- `ligne-proud.txt`: Proudnoob4's script values (the Series S switch and render scale 1/2
  aside), plus the light and texture values below; it also sets the cache folder,
  `%LOCALAPPDATA%\victory\cache-proud`.
- `ligne-eau.txt`: `NV_FLOAT=0`, `BAKE_DELTA=0`, the heat-haze program added to
  `SKIP_PIPELINES`, `SKIP_SYNC=0` (faces) and the five water switches (see [Switches for the water](#switches-for-the-water)).
- `victory shaders` (about a minute) after a new build or a change of shader switches. On a
  fresh cache, `shaders.log` must contain `WAVE64-PAIRS-ONLY translated with paired Wave64`
  five times (the five programs of `VICTORY_WAVE_PAIRS_ONLY`). Later, only programs whose key
  changed are translated again, and the rest come from the cache in a few seconds. The
  console's summary says about 200 programs "do not translate": 195 are containers with no
  program in them, and 5 others are never used in game.
- `victory warm --used` after `victory shaders` or a new graphics driver: it makes ahead the
  pipelines earlier runs drew with (they are written down by `VICTORY_PIPELINE_BOOK=1`).
  The first run after a change that alters many pipelines still makes some in game.
- The log of a run (`victory.log`) is written by PowerShell in UTF-16.

### From a fresh clone

- Everything needed to build is in the repository (Rust toolchain pinned in
  `rust-toolchain.toml`, rustup installs it; MSVC C++ build tools needed). `CARGO_HOME`
  only matters if your user folder has accents (they break mimalloc's build).
- Windows 11: nothing else. Windows 10: put the Agility SDK `D3D12\D3D12Core.dll` beside
  `victory.exe` (or set `VICTORY_D3D12_AGILITY`).
- Run the commands from the repository folder (`ligne-proud.txt` reads `scripts\*.txt`).
- The shader and pipeline cache is local: the first `victory shaders` and the first run fill
  it.

## Open water without dark squares

On Proudnoob4's base the open water was grey/black; with the wave-wide form it got its
colour back but kept **dark rectangles/squares** (shores, sand, shadow reflections). **Here
the water has its colour, its light and no dark squares** (RTX 4090, checked in game,
2026-11-27).

1. The two open-water lighting programs, **`5dc3b25986622949`** and
   **`6f225b641c5b0708`** (`water_shading:CS_TransmissionVolumetrics_Tiled` and
   `_Tiled_LocalLights`), are console **Wave64** compute programs. NVIDIA refuses 64-lane
   waves, and the only form that ran them (wave-wide) approximates their cross-lane code:
   dark squares.
2. They now take the **paired form** (one host thread = console lanes `n` and `n+32`), which
   is exact, selected by name with `VICTORY_WAVE_PAIRS_ONLY`.
3. The paired form refused them because of a **whole-wave FP64 sum** (DPP8, row_mirror,
   `v_permlanex16`, `v_readlane` 32 and 0) that the wave simulation leaves without a shape.
   Fix: such a section, when it only moves data inside each 32-lane half, is **lowered
   instruction by instruction, as the console runs it** (`raw_section`, `lower.rs`).
4. That needed **`v_add_f64`** as a per-lane instruction: lowered with DXIL
   `MakeDouble` / `fadd double` / `SplitDouble`, with a GPU test.

Full explanation, code, switches and commits:
[docs/water-paired-wave64.md](docs/water-paired-wave64.md). (A port onto trustno1's newer
main was tried on 2026-11-28 and dropped: the water came out with patterns there.)

### Switches for the water

All five are in `ligne-eau.txt`. Run `victory shaders` then `warm --used` again after
changing them. `WAVE_WIDE_AUTO` is in the shader cache key; the two lists were not until
commit 85fc0f70 (2026-11-28), which gives each program named in them a key of its own, so
only those programs are translated again.

**Underwater** (run O24): `926c46bab3b86bd6` and `a10179ab7eda0dc3`, the underwater lighting
programs (fxceless #1248, trustno1 #539), were refused by the card in every run, and the view
under water was black with only flares. In the wave-wide list they run: the water is lit.
That left the surface seen from below as a dark, blocky band, with no sand on the sea floor.
Run O25 added `02384a60fda6f2d0` and `6b82bc7d22016cb5` (the other two programs the card
refused) to the wave-wide list: none refused since, and the sea floor came partly back.
Diving still showed a black horizon, with plants left behind on screen.

Run O26 also put the two underwater programs in the paired list (exact, not approximated).
Under water now looks the way the game should: a green haze lit from the surface, the sea
floor visible, no black horizon on diving and no plants left behind. No program was refused
in that run.

| Run | Wave-wide list | Paired list | Under water |
|---|---|---|---|
| before | `5dc3`, `6f22` | `5dc3`, `6f22` | black, flares only; 4 programs refused |
| O24 | + `926c46`, `a10179` | same | lit; surface from below a dark blocky band, no sand |
| O25 | + `02384a`, `6b82bc` | same | 0 refused; sea floor partly back; black horizon on diving, plants left on screen |
| O26 | same | + `926c46`, `a10179` | right: green haze, floor, no black horizon, nothing left on screen |

```powershell
$env:VICTORY_WAVE_WIDE_ONLY="5dc3b25986622949,6f225b641c5b0708,926c46bab3b86bd6,a10179ab7eda0dc3,02384a60fda6f2d0,6b82bc7d22016cb5"
$env:VICTORY_WAVE_PAIRS_ONLY="5dc3b25986622949,6f225b641c5b0708,926c46bab3b86bd6,a10179ab7eda0dc3,bfad8c6743ac5977"   # + CS_HairTileClassify (run O33)
$env:VICTORY_WAVE_PAIRS_FP32="non-ieee-rne-ftz"
$env:VICTORY_WAVE_WIDE_AUTO="0"   # trustno1 #281 off: small black squares on Cal and Jason
$env:VICTORY_WAVE_WHY="1"         # diagnostics in the shaders log
```

## Clouds, light and texture streaming (2026-11-27)

Tested scene by scene on an RTX 4090: opening cutscenes, Lucia with the prison warden, the
car, the two women with the baby, the diner, open water. All these are **runtime switches**
(not part of the shader cache key): no `victory shaders` after changing them. They are all
in `ligne-proud.txt`.

### Light: the stand-in replaces the title's own indirect light (2026-11-28)

The smears on the banknotes, the boat's hull and the skin were in the **indirect light**
only: in shadow, never where the sun lights. Without rays, the title's program that resolves
its screen probes (`CS_ScreenProbes_TemporalResolve_*`) leaves in tiles of the picture what
the probes' memory held, and its history drags those tiles over several frames (shorter
trails at a higher frame rate). Right after that program the stand-in
(`crates/victory-gpu/src/ambient.rs`) raises the light to `AMBIENT` times its estimate and
bounds it by `MOST` times it; `LEFTOVER=0` drops the title's light there altogether.

| Variable | Proudnoob4 | 2026-11-27 | Now | Effect |
|---|---|---|---|---|
| `VICTORY_AMBIENT` | `0.75` | `0.05` | `1.15` (0.8 until run O124) | share of the stand-in's estimate (also scales its floor and caps) |
| `VICTORY_AMBIENT_LEFTOVER` | `0` | `1` | `0` | `0`: the title's indirect light dropped, the stand-in's estimate instead |
| `VICTORY_AMBIENT_MOST` | `2` | `120` | `120` (no effect with `LEFTOVER=0`) | how many times the estimate the title's own light may keep |
| `VICTORY_AMBIENT_MARCH` | `3` | `0` | `0` | no cap on the ray-marched in-scatter: the clouds get their volume back |
| `VICTORY_AMBIENT_AIR` | `1.5` | `0` | `0` | no cap on the air's (froxel) in-scattering |
| `VICTORY_AMBIENT_SHADE` | `1.1,0.6` | `0` | `0.6,0.6` (1.1,0.6 until run O123) | the stand-in's own occlusion: creases, chins, under glasses and caps darker (runs O31-O32: faces and characters get their relief back) |
| `VICTORY_AMBIENT_SPECULAR` | `0.8,0.1` | `0.8,0.1` | `0.65,0.1` (run O125) | the stand-in's share in the glossy light: a little less shine on light surfaces |
| `VICTORY_AMBIENT_REFLECT` | `0.65` | `10` | `0.65` | glossy reflections history at most `REFLECT` x `AMBIENT` x the light around (0.5 in both lines) |
| `VICTORY_AMBIENT_MATCH` | (new) | (new) | `2` | the stand-in raised, as one slow gain for the whole picture, towards the mean of the title's own light: never below 1 nor above 2 |

Runs of 2026-11-28 (uncapped), same route:

| Run | Values | Smears in shadow | Faces, dark places |
|---|---|---|---|
| O11b | 2026-11-27 line | all there | right |
| O14 | `AMBIENT=0.8`, `MOST=4` | a little fewer | right |
| O15 | `AMBIENT=0.8`, `LEFTOVER=0` | **most gone**; a few black pixels, water reflections on the hull | dark places flatter |
| O16 | O15 + `REFLECT=0.65` | most gone (kept) | dark places flatter; the baby's mother's and the warden's faces odd shadows, Jason's beard faint |
| O17 | `AMBIENT=0.8`, `MOST=2`, `REFLECT=0.65` | back on the banknotes, thighs and hull | Jason's beard back, the faces still odd |

Runs of 2026-11-28 afternoon, at 30 fps:

| Run | Change | Result | Kept? |
|---|---|---|---|
| O19 | 30 fps lock instead of uncapped | no sound gaps (uncapped, O18, lost the sound for a few seconds several times); 27.8 fps, p99 54.4 ms | yes |
| O20 | `VICTORY_AMBIENT_SPECULAR_WATER=3`: the water layer of the reflections clamped like glass | it runs, no visible gain on the hull | no (in the code, off) |
| O21 | `AMBIENT=1.0` | Donnie's face white, the car scene still dark | no |
| O22 | `SPECULAR=off` | the car scene no brighter, glasses broken: the darkness is the indirect stand-in | no |
| O23 | `VICTORY_AMBIENT_MATCH=2` | a little brighter, banknotes clean, one of the cleanest runs | **yes** |
| O24-O26 | underwater programs (see [Switches for the water](#switches-for-the-water)) | under water right | **yes** |
| O27 | trustno1 #996 and #1183 (exe rebuilt) | the water see-through from above in the cutscene; sand banks back, except those loaded at the start; 27.8 fps | **yes** |
| O28 | `VICTORY_UNORDERED_NOW_KB=262144` | more of the ground drawn, still black light or a black texture on parts of it; 27.5 fps, 0 refused | **yes** |
| O29 | `MATCH=4` | dark cutscenes brighter, a bit too much at times; characters in play with no shadows at all | no |
| O30 | `MATCH=3` | shadow faults on faces (the baby, the women, the principal; under Cal's glasses); one device removal at the start of the boat mission (programs that ran fine in O29: not reproduced since) | no |
| O31 | `MATCH=3`, `SHADE=1.1,0.6` | bar faces right, details and shadows back in cutscenes; one man and Lucia white-faced | `SHADE` yes |
| O32 | `MATCH=2`, `SHADE=1.1,0.6` | good, a few shadow faults left on bar faces; 28.4 fps | **yes** |
| O33 | `CS_HairTileClassify` (`bfad8c6743ac5977`) in the paired list (its cross-lane code exact, as trustno1 #1296 makes it with its folded form) | beards and hair right; but a car door, a plane, the dog's glasses and half a boat invisible for a while: 4,185 draws dropped for want of dynamic descriptor slots, in two bursts | **yes** (the hair) |
| O34 | O33 + `VICTORY_DYNAMIC_SLOTS=655360` (was 524288) | nothing invisible, 0 draws dropped; 28.1 fps; light shadow spots back on the baby's and the principal's faces | **yes** |

Kept as Proudnoob4 has them: `SETTLE=250,3`, `SPECULAR_ALPHA=clamp` (eyes, glasses).

Runs of 2026-11-30 and 12-01, with the ray-traced programs really left out (see
[Stability](#stability-2026-11-30-to-12-01-runs-o118-o125)):

| Run | Change | Result | Kept? |
|---|---|---|---|
| O122 | the ray-traced list applied again | no crash in the caravan; rooms no longer whitened | **yes** |
| O123 | `LEFTOVER` unset, `MOST=4`, `SHADE=0.6,0.6` | worse: the title's stale probes come back (the green tarp brown-black, marks on Lucia's face, trails on the banknotes) | no: `LEFTOVER=0` stays |
| O124 | `LEFTOVER=0`, `AMBIENT=1.0`, `SHADE=0.6,0.6` | the best so far; shadows still dark, highlights a little strong | yes |
| O125 | `AMBIENT=1.15`, `SPECULAR=0.65,0.1` | a little more light in shadow, less shine on light surfaces; no crash, 19-21 fps | **yes, in the line** |

### Texture streaming: the values of trustno1 PR #168

| Variable | Before | Now |
|---|---|---|
| `VICTORY_TEXTURE_STAGE_MS` | `50` | `64` |
| `VICTORY_EARLY_TEXTURES_MS` | unset | `32` |
| `VICTORY_CARD_ROOM_FOR_TARGETS_MB` | unset | `0` |
| `VICTORY_TEXTURE_ROOM_PERCENT` | unset | `92` |

About half as many textures due per frame (the log's `the queue: ... N of them due`: 380 →
186 on average).

Switch set in the line since run O9 (see the Optimizations table): `VICTORY_RECHECK_FRAMES=<n>,<n>,...` (`draw.rs`): the
frames after an upload at which a texture picked by index is looked at again (default
`4,12,40,120,400,1200,3600`).

### Tried and dropped

- **`VICTORY_RENDER_SCALE` above 2/3** (`0.75`, `1`): the title stops on its own check
  (`int3`, exception `0x80000003`) about 4 s after start, while it reserves its render
  targets. `0.6667` (the title's own minimum) is the most that works.
- **No fixed scale** (the title's dynamic resolution, never below 2/3): a little sharper,
  but faces break (the size changes from frame to frame, and the temporal upscaler's
  history follows it badly).
- **`VICTORY_SAMPLERS_MADE=1`** (static samplers made here instead of loaded from the
  pipeline library, fxceless #1459): no change.
- **FSR instead of the title's own upscaler** (`VICTORY_OWN_UPSCALER` unset): the lingering
  textures stay the same.
- **trustno1 PR #72** (indirect list budget 2^27 → 2^30): not needed here, the log shows 0
  indirect records dropped for want of budget.
- **Leaving out the heat-haze pass** (`731a39171b568298`, as trustno1 does): the banknote
  and boat smears stay. It is left out all the same since run O106 (`ligne-eau.txt`): with
  it, a shimmer like heat haze blurred textures over the whole screen, which the console's
  picture does not have.

## Optimizations (2026-11-28, branch `Optimizations`)

Ported from trustno1-coder/VIctory-NVIDIA and fxceless/victory-fork pull requests, each
kept or dropped by a run of the opening (bar, boat chase) on an RTX 4090:

| What | Where from | Kept? |
|---|---|---|
| Sweeps every 15 s unless the card is past its room line | trustno1 #340 (adapted: no `residency` module here) | yes |
| Console texture formats 189-191 | trustno1 #225 | yes |
| One interpolation mode per signature row | trustno1 #222 | yes |
| Wave-wide form for the cascade-shadow rasters (`VICTORY_WAVE_WIDE_AUTO`) | trustno1 #281 (hand-merged) | in the code, **off** in `ligne-eau.txt`: small black squares on Cal and Jason |
| Wave-wide form before approximate local waves (`VICTORY_WAVE_WIDE_APPROX=1`) | trustno1 #282 | in the code, off (not tested) |
| A moved texture keeps its old view only if its bytes match (`VICTORY_KEEP_SHOWN=checked`) | trustno1 #280 | in the code, not in the line: textures popped in, faces no better |
| Title textures uploaded on the list's prelude, decided at submission (`VICTORY_PRELUDE_UPLOADS=1`) | trustno1 main `91df493e` (hand-ported: preludes are prepared, then recorded, here) | **yes, in the line** |
| A prelude upload checks again that the host has not written the texture | trustno1 #33 | **yes**: every face in the bar right; it left out 64 to 127 uploads over baked skins in a run |
| The pipeline library is not saved mid-burst or under host memory pressure | trustno1 #81 (adapted) | yes |
| A dispatch waits for its compute pipeline, at most 8 s a frame | trustno1 #243 + #315 | yes |
| Pipeline library loads wait only for the same name | fxceless #1442 | yes |
| Textures the title paints unnoticed are looked at every few frames (`VICTORY_RECHECK_HOT=<frames>`) | here (`draw.rs`) | **yes, `1` in the line** (run O9), with `VICTORY_RECHECK_FRAMES` looking every 120 frames up to 1,800: the baby clean; the baby's textures caught 759 frames after instead of 1,769, then every frame |
| NaN scrub on typed buffer stores too | trustno1 #15 | **yes** (`VICTORY_NAN_SCRUB=1` is in the line already): Cal's face shadows right, same fps; about 300 pipelines change, so the first run after `victory shaders` makes them in game (a minute of stops, draws left out meanwhile) |
| Physical page numbers freed are given out again before they pass the title's 21 bits | trustno1 #55 (by hand, `xmem.rs`) | yes (for long sessions; no change seen in a short run) |

Looked at and left out: fxceless #1264 (in this tree already, in a later form), #896 (the
logs drop no texture notice), #1031 (levels on demand are off here), #398 (no gain
claimed, a conflict); trustno1 #294 (n/a here), #283, #83, #347, #318, #87, #295 (low
measured need or heavy conflicts). trustno1's main is 791 commits ahead of this branch's
base with 38 conflicting files: not merged whole.

Later on the same branch:

| What | Where from | Kept? |
|---|---|---|
| The title's indirect light replaced by the stand-in (`AMBIENT=0.8`, `LEFTOVER=0`, `REFLECT=0.65`) | here (runs O14-O17) | **yes** |
| Acid-green and electric-cyan probe garbage dropped from the title's light (`VICTORY_AMBIENT_CHROMA_SCRUB=1`) | trustno1 PR #48 (ambient part) | in the code, off (no effect with `LEFTOVER=0`) |
| The water layer of the reflections clamped like glass (`VICTORY_AMBIENT_SPECULAR_WATER`) | here | in the code, off (run O20: no visible gain) |
| The stand-in raised towards the title's mean (`VICTORY_AMBIENT_MATCH`) | here | **yes, `2`** (run O23) |
| Each program named in the wave lists gets a shader cache key of its own | here (`shader_cache.rs`) | yes |
| The underwater programs and the two other refused ones in the wave lists | here (`ligne-eau.txt`) | **yes** (runs O24-O26) |
| Indirect mesh records with only X run as `(X, 1, 1)`: the terrain under and beside the water is drawn | trustno1 #996 | **yes** (run O27) |
| Small unordered-access textures get their host copies with their views (the terrain's page table) | trustno1 #1183 | **yes** (run O27), with `VICTORY_UNORDERED_NOW_KB=262144` in the line (run O28) |

Run figures (fps / mean of the windows' 99th percentile of frame times): before 27.8 /
62.7 ms; with the ports above 28.4 / 54.9 ms (28.1 fps with #15, its pipelines made);
28.6 / 51.2 ms in run O8; 27.8 / 54.4 ms in run O19 (30 fps lock, the stand-in on).

## Black sand near the player: solved (2026-11-29, runs O51-O91)

**What was wrong.** Two pixel programs of the terrain's near layers, `7684dd778f02c82f` and
`768b3b09838ccf17`, write an infinity into some of their targets. On the console those
targets are unorm, and the card saturates the infinity to 1. Here, `VICTORY_NAN_SCRUB=1`
replaced it with 0. The terrain program that reads those layers (`d4a26c61d22bc186`) then
wrote an albedo of 0: black sand, near the player only.

**The fix, in `ligne-proud.txt`.** Those two programs take an infinity as the largest
finite half of its sign (±65504) and a NaN as 0:

```powershell
$env:VICTORY_NAN_SCRUB="1"; $env:VICTORY_NAN_SCRUB_ONE="7684dd778f02c82f,768b3b09838ccf17"; $env:VICTORY_NAN_SCRUB_ONE_AS="finite"
```

Run O91 checked it: the sand is right near and far, during and after the opening cutscene,
and under water.

**How it was found.** This took several steps:

1. Frame captures with the host copies of every sampled texture read back level by level
   (`VICTORY_LIST_SLOTS`, the `~levels copy` lines, `frame-N-slotS-Lk` PNGs with BC1-3
   decoded).
2. A pixel history: `VICTORY_PIXEL=x,y;...` follows every colour target of the G-buffer op
   by op, in `frame-N-pixel.txt`.
3. A search by halves over the frame's programs, with `VICTORY_NAN_SCRUB_ONE=<prefixes>`
   (only the programs named get a new shader cache key, so a step translates those alone).

These tools are in the diagnostics build only.

**New switches:**

| Switch | What it does |
|---|---|
| `VICTORY_NAN_SCRUB=2` | 1.0 in place of a NaN or an infinity |
| `VICTORY_NAN_SCRUB=3` | the `finite` rule in every program |
| `VICTORY_NAN_SCRUB_ONE=<prefixes>` | the named programs get 1.0, or the `finite` rule with `VICTORY_NAN_SCRUB_ONE_AS=finite` |

**`VICTORY_NAN_SCRUB=3` was tried and dropped.** It brought back:

- the blur oval of the opening cutscene;
- a black sun and black reflections;
- once, a white face on the baby.

It also drew a black, see-through overlay behind the CHAPTER 1 title. That is not the
console's picture: without the overlay, as with the line now, is right.

**Frame rate in run O91.** About 30 fps, the lock of `VICTORY_TARGET_FPS=30`. Frames take
about 15 to 21 ms of preparing out of 33, so a higher lock is worth a try.

**FPS box.** It now has a line `RES <rendered> > <shown>`, and the text is smaller (a
sixtieth of the frame's height a glyph instead of a fortieth). The rendered size is the
largest viewport of the last second drawn with a depth target and three colour targets or
more bound: the scene's G-buffer. Counting every pass with a depth target read 4K > 4K,
because the passes after the upscale run at the output size.

## Stability (2026-11-30 to 12-01, runs O118-O125)

- **The ray-traced programs ran again for three days, unseen.** From `2c10723f` (11-27)
  `ligne-eau.txt` set `VICTORY_SKIP_PIPELINES` to the heat-haze program alone, which threw
  away the ~1,060 ray-traced programs of `ligne-proud.txt`. The software ray tracing ran in
  runs O118-O121: a "device removed" crash in the caravan, rooms whitened, shadows crushed.
  Fixed in `f36877d2` (`+=`). Since then, runs O122-O125 passed the caravan without a crash.
- **The freeze at the binoculars** is gone since run O119, with `VICTORY_LAZY_COPYBACK=0`
  and `VICTORY_LAND_SKIP=0`: the two shortcuts left what the card writes on the card, and the
  title waited on it.
- Ported for it:
  - `b2473a1a`: `VICTORY_REMAP_SYNC=1` (off);
  - `182c9f18`: a blocking fence wait no longer gives up after 250 ms;
  - `60645559`: flights that may write pages land before a page-mapping copy;
  - `db556c3e`: the removal report gives the runtime's class (hung, fault, page fault)
    (fxceless #1214).
- Also on the branch since 11-29: `VICTORY_NATIVE_OUTPUT` (the screen's shape, 3440x1440
  on 21:9), `VICTORY_BORDERLESS=fit`, a VRAM gate on new texture blocks (fxceless
  `2eade68c`), `VICTORY_AFFINITY=fast` (off), `VICTORY_TITLE_VIEWS_CLAMP=1` (off).

**Hardware ray tracing, being tried.** A local branch `hwrt` carries trustno1's PR #3706
(`VICTORY_HW_RT=1`): the title's `XboxBvhBuilder` calls become DXR 1.1 structures, and its
traversal loops become `RayQuery` on the card's RT cores. It builds and its tests pass; it
has not been run in game yet, and is not pushed.

## Other local changes

- fxceless's corner FPS box (`crates/victory-gpu/src/fpsbox.rs`, `stats.rs`; here with a
  line of the rendered and shown sizes, and smaller), a `-Log`
  switch for `scripts/play-nvidia.ps1`, the script-free launch lines `ligne-proud.txt` and
  `ligne-eau.txt`;
- trustno1 PR #58: placed views (the prison warden's pink/violet striped face);
- `VICTORY_RECHECK_FRAMES` and `VICTORY_RECHECK_HOT` (above);
- the light stand-in's switches `VICTORY_AMBIENT_MATCH`, `VICTORY_AMBIENT_SPECULAR_WATER`,
  `VICTORY_AMBIENT_CHROMA_SCRUB` (above; the last two are off).

## Still open

**Water still needs work**

- Solved: **black sand near the player** (2026-11-29, see above).
- **Reflections on the water and the sun's glints** are not right yet. Every ray misses
  (`VICTORY_BVH_MISS=1`), so the water's reflections come from the screen alone or from the
  stand-in.
- **The boat hull** (the white yacht, in the sun) still has dark, speckled blotches where it
  is in a little shadow. Our guess is that hits found in the screen mix with the stand-in's
  misses. Clamping the water layer (run O20) did not help.

**Light, colours and textures**

- **Shadows are too dark**, in the opening cutscenes and in play: in shadow and in dimly lit
  places. Better since run O125 (`AMBIENT=1.15`).
  - `MATCH=2` helped a little.
  - Raising it lights the cutscenes but flattens the characters, and turns some faces white
    (runs O29 to O31).
  - `SHADE=1.1,0.6` gave the characters their relief back (run O32). It is the stand-in's
    occlusion, at 0 since 2026-11-27.
  - A few shadow faults are left on bar faces.
  - `VICTORY_SKIP_WC_BACK=1` is not the cause: it never left anything on the card in run
    O28.
- **Pink, violet and fluorescent-green trees and textures** still show at times, mostly on
  far trees and things still loading (run O125, from the seaplane: whole far islands of
  flat fluorescent green while they load).
- **Light spots on skins** and, now and then, a face texture wrong for a moment (run O125).
- **Donnie did not board the plane** once (run O124): stuck, no crash and nothing in the
  log; likely a game script. Not seen again in run O125.

**Faces** (they change from one run to the next)

- Jason's or Cal's **beard is missing** in some runs. No pipeline is made and no texture is
  late in those runs, so the stand-in is the likely cause. Seen again in run O92, after a
  few launches, together with a missing middle piece of a bridge in a cutscene.
- **Odd shadows** on some faces (the baby's mother, the warden). Once the mother's mouth;
  once the principal's face and Jason's eyes (run O27).
- Faces are right in most runs since `VICTORY_PRELUDE_UPLOADS=1`, but not all: Lucia and the
  dog were white-faced in the car once (run O7b).

**Other**

- **Smears** in shadow (banknotes, thighs): mostly gone with the stand-in, a few black
  pixels left on some clothes. We ruled out several causes:
  - the 30 fps lock (run O11, uncapped: still there);
  - the heat-haze pass;
  - trustno1 #281 (run O12);
  - the ray-traced passes (run O13, left out);
  - the ~260 `placed unordered texture view that is not mirrored` lines: every one is a
    shader view of address 0, a null view the title makes on purpose.
- A **45 or 60 fps cap** is still to try (uncapped loses the sound).
- Solved, for the record: the four effect programs refused from run O7 (`02384a60fda6f2d0`,
  `926c46bab3b86bd6`, `6b82bc7d22016cb5`, `a10179ab7eda0dc3`) all run since `ligne-eau.txt`
  lists them (runs O25 and O26).
- For the record: an RTX 4090 makes host view heaps of 1,000,000 views at most, and the title
  asks for 1,245,184. The title's slots that do not fit are made afresh per draw in the
  dynamic pool, so a bigger pool buys more than the direct slots it takes:
  - with `VICTORY_DYNAMIC_SLOTS=524288`, the pool ran out in bursts (14,829 draws dropped in
    run O23, 4,185 in run O33: things invisible for a while);
  - with `655360` (run O34), none were dropped;
  - the code allows up to 750,000.

  Runs O91 and O92 log about 260 to 270 `title slot past the host heap` lines, so some
  title slots are read past the heap after all. Those views read nothing, which could leave
  parts of models or textures out (the bridge, the beards). Still to look at.

## Credits

This is a tree of other people's work. The history is kept, and commits taken from
elsewhere name the commit and its author.

- **[Proudnoob4/VIctory-NVIDIA](https://github.com/Proudnoob4/VIctory-NVIDIA)**: the base
  (precompiled shaders and pipelines, frame pacer, launcher values).
- **[trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)**: the
  NVIDIA work under it and the pull requests ported here.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**: the paired Wave64
  form, the FPS box, and the pull requests ported here.
- **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**: threading,
  write relay, card fills, copy queue, texture read-back.
- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and its contributors: the
  loader, the runtime services, the Direct3D 12 back end and the shader recompiler.
- Also carried through those trees: DexNom/VIctory, Belobug/VIctory-Belobug-AMD,
  FQY55kai/ZJOU-VICTORY, myokex/victory-amd, ZigZagBoi1/ScarlettPort (render scale, own
  upscaler, watchdog patches), Geckomacabre and cxy0072019-sketch.
- Changes here were made with [Claude Code](https://claude.com/claude-code).

Commands and debugging switches of upstream: [docs/README-fxceless.md](docs/README-fxceless.md);
the 7900 XTX fork's findings: [docs/findings.md](docs/findings.md). Every `VICTORY_...`
switch is described in a comment where it is read.

## License

GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE); the one file that is not covered is
named in [docs/asset-policy.md](docs/asset-policy.md).
