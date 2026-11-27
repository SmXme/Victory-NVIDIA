# Open water without dark squares on NVIDIA: the paired Wave64 fix

Branch `main` of this repository (local name `almost30FPS`). Status 2026-11-27, RTX 4090,
Windows 11: **the open water has its light and colour, and no dark blocks or squares**
(shores, sand, shadow reflections checked in game). This file is written so that someone
(or their Claude) with only this repository can port the fix to another tree, in particular
trustno1-coder/VIctory-NVIDIA.

---

## 1. Symptoms, in the order we saw them

| Stage | What the water looked like | Why |
|---|---|---|
| Proudnoob4 base, untouched | grey/black water, black sun reflections | 2 water programs (and 3 effect programs) refused by D3D12 (`E_INVALIDARG`): not run at all |
| + wave-wide form for the 2 programs (`e647ece`) | right colour, **big dark rectangles** | the wave-wide form is an approximation of the cross-lane code |
| + trustno1 PR #35 (LDS init hoist) and PR #45 (transmission tiles) | right colour, **small dark squares** (on shores / sand / shadow reflections) | approximation still there |
| trustno1 `35c1560` (for comparison) | no squares, but **no water light** | the 2 programs are just left out (F1: *Water light: Off (no dark block)*) |
| + paired form + raw sections + `v_add_f64` (this branch) | **right colour, light, no squares** | the 2 programs now run exactly as on the console |

## 2. The two programs

| Program (first 16 hex of the container's BLAKE3) | What |
|---|---|
| `5dc3b25986622949` | open-water lighting, compute |
| `6f225b641c5b0708` | open-water lighting, compute |

Both are **console Wave64 compute** programs, groups of 64 threads (one console wave), with
LDS and barriers. NVIDIA hosts run 32-lane waves; D3D12 refuses a 64-lane wave size on them
(`E_INVALIDARG`), so the translator has to run one console wave of 64 on 32 host lanes.

The translator has three ways to do that:

| Form | How | For the water |
|---|---|---|
| default (split) | refused for these programs | black water |
| **wave-wide** (`VICTORY_WAVE_WIDE`) | two host waves of 32 cooperate through LDS, cross-lane code is modelled by the wave simulation (`wave.rs`) | colour OK, dark squares (sums done in another order / approximations) |
| **paired** (fxceless/victory-fork, `paired.rs`, `paired_fp32.rs`) | **one host thread runs console lanes `n` and `n + 32`** (two `LaneState`s: `swap_lanes`, `both()`, `put_lanes`), one host wave = one console wave | **exact** |

## 3. What inside the programs blocked the exact (paired) form

Each program ends in a **whole-wave FP64 sum** (a section that starts with
`s_or_saveexec_b64 s[..], -1`, i.e. all 64 lanes on):

```
v_cndmask_b32 v2, 0, v6, s[12:13]          ; lane value or 0.0 (f64 in v[2:3])
v_cndmask_b32 v3, 0, v7, s[12:13]
v_mov_b32 v4, v2 dpp8:[...]                ; three DPP8 steps
v_mov_b32 v5, v3 dpp8:[...]
v_add_f64 v[2:3], v[4:5], v[2:3]
... (x3)
v_mov_b32 v4, v2 row_mirror                ; DPP ctrl 0x140
v_mov_b32 v5, v3 row_mirror
v_add_f64 v[2:3], v[4:5], v[2:3]
v_permlanex16_b32 v4, v2, 0, 0             ; swap the two 16-lane rows
v_permlanex16_b32 v5, v3, 0, 0
v_add_f64 v[2:3], v[4:5], v[2:3]           ; now every lane of each 32-lane half holds its half's sum
v_readlane_b32 s14, v2, 32                 ; the upper half's sum ...
v_readlane_b32 s15, v3, 32
v_add_f64 v[2:3], s[14:15], v[2:3]         ; ... added to every lane
v_readlane_b32 sN, v2, 0                   ; the total
s_mov_b64 exec, s[12:13]                   ; end of section
```

(shape of the code; offsets `0x5d0`, `0x2bcc`, `0x2fe0`, `0x3464`... in the first program,
`0x5e0`, `0x2da4`, ... in the second).

The paired form first runs every whole-wave section through the wave simulation
(`wave.rs`: `sections` / `simulate` give each value the section leaves a `Shape`). For this
FP64 tree the simulation **left a value with no shape**, and `paired_section_inst` refused
the program (`UNKNOWN`). Once that was fixed, the next refusal was
`GFX10 code at 0x7e8: v_add_f64 is not supported` (`0x7f8` in the second program): the
lowering had no `v_add_f64` outside the simulation.

The refusals are visible in the output of `victory shaders` with `VICTORY_WAVE_WHY=1`.

## 4. The fix, step by step

### 4.1 Pick the programs by name (`e647ece`, `mod.rs`)

`translate()` now computes the program's name (`blake3::hash(container).to_hex()[..16]`,
the same name the run logs print) into a thread-local `PROGRAM_NAME`, then calls the old body
(`translate_any`). Two lists use it:

- `VICTORY_WAVE_WIDE_ONLY=<hash>,<hash>`: `wave_wide_only()` is OR-ed into `wide_on`
  in `emit()`, so the listed programs take the wave-wide form (the fallback);
- `VICTORY_WAVE_PAIRS_ONLY=<hash>,<hash>`: `wave_pairs_only()`; in `emit()`, right after
  `lower::take_needs()`, a CS + wave64 program on a 32-lane host that is listed tries
  `paired(c, native, p)` first:

```rust
if native.stage == HwStage::Cs && native.wave64 && lower::host_max_wave() == 32 && wave_pairs_only() {
    match paired(c, native, p) {
        Ok((shader, Some(32))) => { eprintln!("WAVE64-PAIRS-ONLY translated with paired Wave64"); return Ok(shader); }
        Ok((_, wave)) => eprintln!("WAVE64-PAIRS-ONLY unexpected wave {wave:?}; falling back"),
        Err(e) => eprintln!("WAVE64-PAIRS-ONLY refused: {e}; falling back"),
    }
    lower::take_needs();
}
```

If the paired form refuses, the program falls back to the other forms (wave-wide thanks to
the first list): never worse than before.

### 4.2 Port the paired form (`1499e0c`)

From fxceless/victory-fork `origin/main` (paired form of PiloteCode #854, darkworldhm
840243e2, #1419, 3ab5c12, e3307c7):

- `crates/victory-shader/src/emit/paired.rs`, `paired_fp32.rs` copied as they are, except:
  `paired_fp32.rs` sets `self.s.m.exact_floats = true` upstream; this tree has no fast-math
  flag, the line is a comment;
- `bitcode.rs`: cast `FpExt = 8`;
- `mod.rs`: `fn paired(c, native, p)` (threads == 64, not spilled, one-entry prologue, only
  LDS ops `supports_paired_lds` knows, `group_sync`; builds the `structure_wide` loop, then
  `lower::with_paired_lanes(|| emit_program(...))`). **Only groups of one console wave**
  (this tree's thread numbering has no counter for several);
- `lower.rs` hooks:
  - `mod paired; mod paired_fp32;`, `struct LaneState` (vals, floats, bools, lane_bits,
    lane_fail, mask_phis, pending_masks, data_phis, handles, strides, clane),
    `fn lane_scalars`, the `PAIRED` thread-local, `with_paired_lanes`;
  - `Lower` fields `paired_fp32`, `twin`, `upper`, `lds_last`, `lane_scalars`;
  - constructor: in the paired case `threads = [32 * waves, 1, 1]`, LDS dwords,
    `console_lanes = true`, wave size 32;
  - main loop: for each block, inputs and `block_phis(b)` (split into its own function)
    for each lane, `lds_last = None`, `paired_inst`, `replay_paired_fp32`,
    `paired_section_inst`; `fill_phis` over both lanes;
  - `mask_dword` ballots both lanes; `scc_some` and `wave_wide` have a twin branch;
  - `console_thread` = `lane + (upper ? 32 : 0)`; `console_lane`, `lane_bit` take the twin
    into account; `thread_id` uses the console's `cs.threads`;
  - LDS goes through `paired_lds`; `s_barrier` forces `mode_val |= 1 | 8` with a twin;
  - DPP row lane, `paired_fp32_op` for `v_add/min/max_f32`, `v_readlane`/`v_writelane`
    lane `& 63`, refusal of lane phis and of branches that split the two halves,
    `strict = self.twin.is_some() || ...`.

`VICTORY_WAVE_PAIRS_FP32=non-ieee-rne-ftz` is the FP32 behaviour of the paired form's
float reductions (upstream fxceless value for these two programs).

### 4.3 `Section::reads` in the paired form (`646bd2e`, `paired.rs`)

This tree's wave simulation records, per section, `reads`: one lane of a VGPR the section
left, read by `v_readlane` after the section. The paired form did not know it. In
`paired_inst`, before the cross-lane match:

```rust
if name == "v_readlane_b32"
    && let Some(&(_, w)) = inst.writes.first()
    && let Some(sh) = self.sections.get(&b).and_then(|s| {
        s.iter().filter(|s| s.1.end < i).find_map(|s| s.1.reads.get(&w).copied())
    })
{
    let made = match sh {
        Shape::Active(..) | Shape::Prefix(..) => self.paired_shape(sh),
        _ => self.both(|l| l.shape(sh, false)),
    };
    match made {
        Ok([lo, hi]) => self.put_lanes(w, Val::I32(lo), Val::I32(hi)),
        Err(why) => self.put_lanes(w, Val::Missing(why), Val::Missing(why)),
    }
    return Ok(());
}
```

And in `paired_section_inst`, the `None => Err(UNKNOWN)` arm prints, under
`VICTORY_WAVE_WHY`, `WAVE64-PAIRS section at <start>: <offset> <inst> leaves a value with
no shape`. That is the line that pointed at the FP64 sums.

### 4.4 Section dump (`daf2f4d`, `lower.rs`, diagnostics only)

At the end of `find_sections`, with a twin and `VICTORY_WAVE_WHY`: every whole-wave section
is printed as `WAVE64-SECTION` lines (instructions, shapes, lane reads, values left, and the
code after the section that reads them). Not needed for the fix; it is how the FP64 tree
of section 3 was read.

### 4.5 Raw sections: run the section as the console runs it (`c8bc429`, `lower.rs`) — **the key step**

Idea: in the paired form, the host wave of 32 holds console lanes 0-31 on the "lower" side
and 32-63 on the "upper" side of the same 32 threads. Every DPP8 / row_mirror /
`v_permlanex16` in that sum moves data **inside one 32-lane half**, and the paired lowering
of DPP/permlane uses the host lane (`WaveGetLaneIndex`) and reads the current side
(`read_lane`), so inside each half it does exactly what the console does. `v_readlane`
already picks the lower or upper side (`paired_cross`). So such a section does not need the
simulation at all: lower it instruction by instruction, for both sides.

In the main loop, where a whole-wave section starts:

```rust
if self.twin.is_some() && self.raw_section(b, i, end) {
    for j in i + 1..end {
        self.paired_inst(b, j)?;
    }
    i = end;
    continue;
}
```

```rust
fn raw_section(&self, b: usize, start: usize, end: usize) -> bool {
    if std::env::var_os("VICTORY_WAVE_PAIRS_RAW").is_some_and(|v| v == "0") {
        return false;
    }
    let insts = &self.x.p.blocks[b].insts;
    let sec = &self.sections[&b][&start];
    // a value the section leaves for later code, with no shape from the simulation
    let unshaped = insts[start + 1..end].iter().flat_map(|i| &i.writes)
        .any(|&(_, w)| self.section_out.contains(&w) && !sec.shapes.contains_key(&w));
    // nothing that crosses the two halves or changes EXEC
    let halves_only = insts[start + 1..end].iter().all(|i| {
        let n = i.name();
        !(n.starts_with("ds_") || n.starts_with("v_mbcnt") || n == "v_writelane_b32")
            && i.write(Reg::S(EXEC)).is_none()
            && i.write(Reg::S(EXEC + 1)).is_none()
    });
    let take = unshaped && halves_only;
    if std::env::var_os("VICTORY_WAVE_WHY").is_some() {
        eprintln!("WAVE64-PAIRS section at {:#x}: unshaped={unshaped} halves_only={halves_only} -> {}",
            insts[start].machine.offset,
            if take { "run as the console runs it" } else { "simulated" });
    }
    take
}
```

Sections the simulation handles are untouched (only `unshaped` ones are taken), so other
programs do not change. `VICTORY_WAVE_PAIRS_RAW=0` turns this off.

### 4.6 `v_add_f64` lowered (`45eabdd`, `valu_op` in `lower.rs`)

Raw sections need `v_add_f64` as a plain per-lane instruction. New arm at the start of
`match name` in `valu_op` (before `"v_mad_u64_u32"`):

```rust
"v_add_f64" => {
    if v.clamp || v.omod != 0 || v.opsel != 0 { return Err("v_add_f64 with output modifiers"); }
    for k in 0..2 {
        match v.src.get(k) {
            Some(Operand::Vector { .. } | Operand::Scalar { .. } | Operand::Const(128..=208)) => {}
            _ => return Err("a v_add_f64 operand other than a register or an integer constant"),
        }
    }
    let (a, b) = (self.src64(inst, 0)?, self.src64(inst, 1)?);
    let f64t = self.s.m.double();
    self.s.flags |= flags::DOUBLES;
    let i32t = self.s.t.i32;
    let split_ty = self.s.m.named_struct("dx.types.splitdouble", vec![i32t, i32t]);
    let double = |l: &mut Self, x: V| {
        let (lo, hi) = l.split64(x);
        l.s.op(c, "makeDouble.f64", Attr::ReadNone, f64t, 101, &[lo, hi])
    };
    let (a, b) = (double(self, a), double(self, b));
    let sum = self.s.m.bin(c, Bin::Add, a, b);
    let split = self.s.op(c, "splitDouble.f64", Attr::ReadNone, split_ty, 102, &[sum]);
    let lo = self.s.m.extract(c, split, 0);
    let hi = self.s.m.extract(c, split, 1);
    let Some(Operand::Vector { reg, .. }) = v.dst else { return Err("a 64-bit result"); };
    self.write(inst, Reg::V(reg), lo, guard);
    self.write(inst, Reg::V(reg + 1), hi, guard);
    Ok(())
}
```

(DXIL `MakeDouble` = 101, `SplitDouble` = 102; `fadd double` is IEEE on NVIDIA, as on the
console.) Test `emit::valu_tests::v_add_f64_matches_ieee754` runs it on the GPU and WARP
(both halves of the result, against Rust's `a + b`, normal/infinite/tiny/signed-zero cases).

### 4.7 What the shader log shows when it works

`victory shaders <shaders.rpf> 2> shaders.log` with the switches of section 5:

```
WAVE64-PAIRS section at 0x5d0: unshaped=true halves_only=true -> run as the console runs it
WAVE64-PAIRS section at 0x2bcc: unshaped=true halves_only=true -> run as the console runs it
...
WAVE64-PAIRS-ONLY translated with paired Wave64
...
WAVE64-PAIRS-ONLY translated with paired Wave64
```

Two `translated` lines (one per program), no `refused`. The summary line still says
`200 do not translate` on this tree: 195 containers without a vertex/pixel/compute/mesh
program and 5 `a descriptor read only as data` programs, none of them the water.

## 5. Switches (`$env:` values) used for the verified run

**The shader cache key includes every `VICTORY_*` value the shader crate reads.** Set the
values in a PowerShell window, then run `victory shaders` and the game **from that same
window**; otherwise the game misses the cache or uses old translations.

### 5.1 The water

| Variable | Value | Role |
|---|---|---|
| `VICTORY_WAVE_PAIRS_ONLY` | `5dc3b25986622949,6f225b641c5b0708` | the paired form for these 2 programs |
| `VICTORY_WAVE_WIDE_ONLY` | `5dc3b25986622949,6f225b641c5b0708` | fallback if the paired form refuses |
| `VICTORY_WAVE_PAIRS_FP32` | `non-ieee-rne-ftz` | FP32 behaviour of the paired form |
| `VICTORY_WAVE_WHY` | `1` | diagnostics in the shaders log (optional) |
| `VICTORY_WAVE_PAIRS_RAW` | not set (`0` = off) | raw sections |

### 5.2 Faces (from Proudnoob4 / fxceless#1268, not related to the water)

| Variable | Value | Role |
|---|---|---|
| `VICTORY_NV_FLOAT` | `0` | better skin (overrides `7` in `ligne-proud.txt`) |
| `VICTORY_BAKE_DELTA` | `0` | fixes muddy faces |
| `VICTORY_SKIP_PIPELINES` | `none` | no ray-tracing skip list |
| `VICTORY_SKIP_SYNC` | `0` | |

5.1 and 5.2 together are `ligne-eau.txt` (one line, `Invoke-Expression` it **after**
`ligne-proud.txt`).

### 5.3 Everything else

`ligne-proud.txt` (one line, `Invoke-Expression` it): Proudnoob4's script values without
the script (cache dir `%LOCALAPPDATA%\victory\cache-proud`, relay, card steps, texture
staging, pipelines, render scale 0.6667 + own upscaler, precise 30 fps pacing, ...), with
the light (stand-in) and texture-streaming values changed for the clouds and cutscenes:
see the README, *Clouds, light and texture streaming*. None of those is in the shader
cache key.

### 5.4 Full sequence

```powershell
# build (CARGO_HOME without accents: the accented user folder breaks mimalloc's build)
$env:CARGO_HOME="C:\cargo"; cargo build --release -p victory

# switches, all in ONE PowerShell window, from the repository folder, in this order
Invoke-Expression (Get-Content .\ligne-proud.txt -Raw)
Invoke-Expression (Get-Content .\ligne-eau.txt -Raw)   # = 5.2 (faces) + 5.1 (water)

# translate every shader again (after a build that changes the translator, or new switch values)
target\release\victory.exe shaders "<game folder>\shaders.rpf" 2> shaders.log
# optional: build the pipelines past runs used
target\release\victory.exe warm --used

# play
target\release\victory.exe run "<game folder>\game_scarlett_master.exe" --execute 2> victory.log
```

Check: `Get-ChildItem Env:VICTORY_WAVE*` shows the 4 values; `shaders.log` has the two
`translated with paired Wave64` lines.

## 6. Commits (oldest first)

| Commit | Files | What |
|---|---|---|
| `e647ece` | `mod.rs`, `Cargo.toml` (blake3) | program names, `VICTORY_WAVE_WIDE_ONLY` |
| `1499e0c` | `paired.rs`, `paired_fp32.rs`, `lower.rs`, `mod.rs`, `bitcode.rs` | paired form port, `VICTORY_WAVE_PAIRS_ONLY` |
| `3d17f7e` | `water_tile_append.rs`, `mod.rs` | trustno1 PR #45: transmission tile allocation on wave32 hosts |
| `1ab523f` | `lower.rs`, `wave64_tests.rs` | trustno1 PR #35: hoist constant LDS accumulator inits behind an entry barrier |
| `646bd2e` | `paired.rs` | `Section::reads` in the paired form, WHY line |
| `daf2f4d` | `lower.rs` | `WAVE64-SECTION` dump |
| `c8bc429` | `lower.rs` | raw sections |
| `45eabdd` | `lower.rs`, `valu_tests.rs` | `v_add_f64` + test |

All under `crates/victory-shader/src/emit/`. Patches:
`git format-patch e647ece~1..45eabdd -- crates/victory-shader Cargo.lock`.

## 7. Porting to trustno1-coder/VIctory-NVIDIA

Checked at trustno1 `main` `29d8dbf`: **no paired form** (`paired.rs`, `with_paired_lanes`,
`VICTORY_WAVE_PAIRS_*` absent). Its `main` does **not** contain PR #35 (`hoist_lds_inits`) nor PR #45 (`water_tile_append.rs`) either: apply `1ab523f` and `3d17f7e` too. Its wave simulation
already models `v_add_f64` whole-wave sums (`b17b69f`), like this tree. The water programs
are left out there by default (`35c1560`, `VICTORY_WATER_LIGHT=1` runs them).

1. Apply `e647ece` (program names + `VICTORY_WAVE_WIDE_ONLY`; small, `mod.rs`).
2. Port the paired form as in `1499e0c` (section 4.2). This is the big part: `paired.rs`
   and `paired_fp32.rs` copy over, the `lower.rs` hooks must be placed by hand in trustno1's
   `lower.rs` (this tree's `lower.rs` comes from trustno1's, so most hunks should land close).
3. Apply `3d17f7e` (PR #45), `1ab523f` (PR #35), `646bd2e`, `c8bc429`, `45eabdd` (and `daf2f4d` for the dump).
4. Make *Water light* (`35c1560`) run the two programs (they now translate exactly) instead
   of leaving them out, or set `VICTORY_WATER_LIGHT=1`.
5. `cargo test --release -p victory-shader`, then `victory shaders ... 2> shaders.log` with
   section 5.1's switches, and look for the two `translated with paired Wave64` lines. If a
   `refused: ...` line appears instead, `VICTORY_WAVE_WHY=1` names the instruction; the same
   approach (lower it per lane, or take the section raw) applies.

## 8. Tests

`cargo test --release -p victory-shader`: 328 pass; 3 fail that already failed on this tree
before these commits (`emit::lds::tests::atomics_are_rmw_and_require_lane_privacy`,
`multi_cluster_mixed_width_loop_phi_and_unknown_ds_refused`,
`waw_and_byte_access_and_u24_checks`).

## 9. Still open on this branch

- some textures linger, smear or are blocky (banknote shadows, some arms and skin, the
  boat's hull). No switch changes them; likely lead in the README, *Still open*: unordered
  views of placed textures that are not mirrored, whose writes are lost;
- three effect programs still refused (`02384a60fda6f2d0`, `926c46bab3b86bd6`,
  `6b82bc7d22016cb5`, wave64; `926c46bab3b86bd6` has a barrier in a block where not all
  lanes run);
- some faces (the prison warden's face/neck, the two women with the baby) are sometimes
  wrong for a whole run (fine on other runs; probably loading).

The clouds, once worse than in trustno1's build, were fixed by switches (no code): README,
*Clouds, light and texture streaming*.
