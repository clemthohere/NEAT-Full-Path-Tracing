<!-- NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer -->
<!-- Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice. -->

# Point 9a Design Note: Reused Glossy Paths via Symmetric Pairwise Spatial Reconnection

Written from first principles under Rule 6 (no NVIDIA proprietary SDK code; derived directly from Lin et al. 2022, *"Generalized Resampled Importance Sampling: Foundations of ReSTIR"*, ACM TOG / SIGGRAPH 2022, and Lin et al. 2026, *"ReSTIR PT Enhanced"* — symmetric pairwise spatial reuse).

## 1. Motivation and Scope (Turn 5a: Spatial Pairs First)

In `v0.18.5`, diffuse paths (`!o.one` matte and `o.one` rough surfaces) share paths across neighbours and one prior frame via `chooseWay` / `ways` (`OFF_PATHS`, `OFF_ENDS`). Glossy mirror paths (`settleGleam`, where `o.coatRay || (!o.one && !s.person)`) do **not** participate in `chooseWay`. Previously they relied on:

- `glints` (`OFF_FLUX`, `OFF_REST`) for analytic reflections of the tile's top 8 emissive spots at night, and
- `glitter` (`OFF_GLITTER`, 16 bytes/px = 32 MiB at `Size::Usual`, 76 MiB at `Size::Large`), which only ran when `shown > 0` and `mirrorSpread > 0.02`, queried 4 asymmetric neighbours **without visibility rays**, and rejected every hit closer than `4x` pixel spacing (`GLITTER_APART = 4.0`).

As a result, glossy surfaces mirroring dim rooms, indoor lamps, nearby furniture, car paint, tiles, varnished floors, and mid-roughness metals (`rough` in `[0.145, 0.50]`) received zero spatial path reuse.

**Point 9a** implements **spatial-only symmetric pairwise reconnection** (`path_pairs`, `tune2` bit 9 = `0x200`):

- **Zero temporal history buffer (`0 MiB` extra persistent VRAM):** avoids the `128–304 MiB` `OFF_KEPT` history cost and eliminates temporal DLSS Ray Reconstruction correlation ("crawling blotches").
- **Retires `glitter()` (`~0 MiB` net VRAM delta):** reuses the existing 16-byte/px `OFF_GLITTER` slot (storing the reconnection hit normal in the low 16 bits of word 3) and aliases an 8-byte/px transient handoff (`pairAuxAt`) into the dead tail of `OFF_RAYS` (`PIXELS * 24 .. PIXELS * 32`) after `SettleGleam` / `Settle` finish.
- **Bit-exact switch-off (Rule 2):** `set path_pairs off` restores `v0.18.5` (including `glitter`) bit for bit.

## 2. Target Integral and Shift Mapping

For an isotropic glossy pixel $A$ (`dull_(by)` with `by.much == 0`, surface point $\mathbf{x}_A$, ray origin $\mathbf{o}_A = \text{from}_A$, mirror normal $\mathbf{n}_A$, geometric normal $\mathbf{g}_A$, GGX VNDF lobe $L_A$), `OFF_GLOW` (or `otherAt` for clearcoat) estimates:

$$I_A = \int_{\Omega^+} f_A(\boldsymbol{\omega})\, d\boldsymbol{\omega}, \qquad f_A(\boldsymbol{\omega}) = L_i(\mathbf{o}_A, \boldsymbol{\omega})\, G_A(\boldsymbol{\omega})\, p_{\text{VNDF}, A}(\boldsymbol{\omega})\, V(\mathbf{o}_A, \boldsymbol{\omega})$$

where $G_A(\boldsymbol{\omega}) = \text{shadowing}(\text{by}_A, \boldsymbol{\omega})$ is the Heitz (2018) Smith height-correlated shadowing-masking ratio $G_2 / G_1(\mathbf{v}_A)$, and $p_{\text{VNDF}, A}(\boldsymbol{\omega}) = \text{lobeChance}(L_A, \boldsymbol{\omega})$.

When `glints` renders a subset $\Omega_{\text{lit}, A}$ of tile spots analytically (and `OFF_REST` handles unlisted bright crowd spots $\Omega_{\text{crowd}, A}$), the residual ray-traced integrand is $f^{\text{res}}_A(\boldsymbol{\omega}) = \mathbf{1}_{\boldsymbol{\omega} \notin \Omega_{\text{lit}, A} \cup \Omega_{\text{crowd}, A}}\, f_A(\boldsymbol{\omega})$.

Each pixel samples $\boldsymbol{\omega}_A$ from the mixture solid-angle PDF:

$$p_A(\boldsymbol{\omega}) = p_{\text{spots}, A}(\boldsymbol{\omega}) + (1 - s_A)\, p_{\text{VNDF}, A}(\boldsymbol{\omega})$$

where $p_{\text{spots}, A} = 0$ and $s_A = 0$ when `shown == 0` or `!SIGNS`.

### Reconnection Shift Map $T_{A \to B}$ and Exact Jacobian

Given $A$'s primary glossy ray hitting $\mathbf{y}_A = \mathbf{o}_A + t_A \boldsymbol{\omega}_A$ with hit normal $\mathbf{n}_{y_A}$:

1. **Sky / infinite hit ($t_A > 5000$):** parallel shift $\boldsymbol{\omega}'_{B \leftarrow A} = \boldsymbol{\omega}_A$, with unit Jacobian $|J_{A \to B}| = 1$.
2. **Finite hit ($0 < t_A \le 5000$):** reconnection shift to fixed world vertex $\mathbf{y}_A$:
   $$\mathbf{v}_{B \to A} = \mathbf{y}_A - \mathbf{o}_B, \qquad r_B = \|\mathbf{v}_{B \to A}\|, \qquad \boldsymbol{\omega}'_{B \leftarrow A} = \frac{\mathbf{v}_{B \to A}}{r_B}$$
   By solid-angle change of variables at surface element $dA(\mathbf{y}_A)$ (Lin et al. 2022, Eq. 11):
   $$|J_{A \to B}| = \left|\frac{\partial \boldsymbol{\omega}'_{B \leftarrow A}}{\partial \boldsymbol{\omega}_A}\right| = \frac{t_A^2}{r_B^2} \cdot \frac{|\boldsymbol{\omega}'_{B \leftarrow A} \cdot \mathbf{n}_{y_A}|}{|\boldsymbol{\omega}_A \cdot \mathbf{n}_{y_A}|}$$

When pixel $B$'s sample $\boldsymbol{\omega}_B$ is shifted to pixel $A$, its induced solid-angle density in $A$'s domain is:

$$q_{B \to A}(\boldsymbol{\omega}'_{A \leftarrow B}) = \frac{p_B(\boldsymbol{\omega}_B)}{|J_{B \to A}|} = p_B(\boldsymbol{\omega}_B)\, |J_{A \to B}|$$

## 3. Symmetric Reconnection Domain $\mathcal{D}_{AB}$

For $T_{A \to B}$ and $T_{B \to A}$ to be exact mutual inverses on $\mathcal{D}_{AB}$ (guaranteeing zero shift bias), every domain predicate is **strictly symmetric** in $(A, B)$:

1. **Surface compatibility:** same coat layer (`coatRay`), $\mathbf{g}_A \cdot \mathbf{g}_B > 0.90$, plane deviation $\max(|(\mathbf{p}_B - \mathbf{p}_A)\cdot\mathbf{g}_A|,\, |(\mathbf{p}_A - \mathbf{p}_B)\cdot\mathbf{g}_B|) \le 0.02 + 0.01 \cdot \frac{z_A + z_B}{2}$, $\mathbf{n}_A \cdot \mathbf{n}_B > 0.75$, $|r_A - r_B| \le 0.15$, and $\max(\alpha_A, \alpha_B) \le 3 \max(\min(\alpha_A, \alpha_B), \text{LOBE\_LEAST})$.
2. **Horizon & same-side hit:** ray above shading and geometric hemispheres at both $A$ and $B$; for finite hits, $(\boldsymbol{\omega}_A \cdot \mathbf{n}_{y})(\boldsymbol{\omega}'_{B \leftarrow A} \cdot \mathbf{n}_{y}) > 0$ (both endpoints on the same side of two-sided surfaces) with $|\boldsymbol{\omega}_A \cdot \mathbf{n}_y| > 0.02$ and $|\boldsymbol{\omega}'_{B \leftarrow A} \cdot \mathbf{n}_y| > 0.02$.
3. **Spread-based distance gate (Point 9 Step 3):**
   $$\min(t_A, r_B) > \frac{\|\mathbf{o}_B - \mathbf{o}_A\|}{\max(2.5\, \min(\alpha_A, \alpha_B),\, 0.08)} \cdot \delta_{AB}$$
   where $\delta_{AB} \in [0.85, 1.15]$ is dithered from Point 0's deterministic RNG `packDice(min(idxA, idxB), gTick)` so no hard spatial threshold edge appears.
4. **Symmetric Jacobian bound:** $\frac{1}{3} < |J_{A \to B}| < 3$ (equivalent to $\frac{1}{3} < |J_{B \to A}| < 3$).
5. **Mutual visibility:** confirmed by one `clear(o_B, w_BA, ...)` ray (`LIGHT_SEES`) per direction — the same single visibility result serves **both** pixel $A$'s MIS weight and pixel $B$'s reconnected sample (halving visibility cost per pixel).

## 4. Unbiased Symmetric Pairwise MIS Estimator

For an unordered compatible pair $\{A, B\}$ where both pixels traced a glossy ray (`sentA = sentB = 1`):

$$\hat{I}_A = \frac{f^{\text{res}}_A(\boldsymbol{\omega}_A)}{p_A(\boldsymbol{\omega}_A) + \mathbf{1}_{\mathcal{D}_{AB}}(\mathbf{y}_A)\, q_{B \to A}(\boldsymbol{\omega}_A)} + \mathbf{1}_{\mathcal{D}_{AB}}(\mathbf{y}_B)\, \frac{f^{\text{res}}_A(\boldsymbol{\omega}'_{A \leftarrow B})}{p_A(\boldsymbol{\omega}'_{A \leftarrow B}) + q_{B \to A}(\boldsymbol{\omega}'_{A \leftarrow B})}$$

**Proof of unbiasedness:** At every $\boldsymbol{\omega} \in \Omega^+_A$, if $\mathbf{y}(\boldsymbol{\omega}) \notin \mathcal{D}_{AB}$ then the MIS weights sum to $1 + 0 = 1$; if $\mathbf{y}(\boldsymbol{\omega}) \in \mathcal{D}_{AB}$ then $w_{A \leftarrow A}(\boldsymbol{\omega}) + w_{A \leftarrow B}(\boldsymbol{\omega}) = \frac{p_A}{p_A + q_{B \to A}} + \frac{q_{B \to A}}{p_A + q_{B \to A}} = 1$. Hence $\mathbb{E}[\hat{I}_A] = I^{\text{res}}_A$ identically, with zero energy loss, zero occlusion bias, and zero Jacobian-clamping bias.

**Firefly immunity & T11 HDR safety:** Because $p_A(\boldsymbol{\omega}'_{A \leftarrow B}) \ge (1 - s_A)\, p_{\text{VNDF}, A}(\boldsymbol{\omega}'_{A \leftarrow B})$ appears directly in the denominator of the shifted contribution, the BRDF/PDF ratio is structurally bounded by $\frac{1}{1 - s_A} \le 2.0$, preventing division-by-tiny-PDF fireflies on dark night water and preserving clean linear HDR peaks for RenoDX.4 PhotopicDRT (`T11`).

**Zero-bias ray skip:** When `ownA.y == 0` (black hit) or both endpoints exclude the spot via `glints`/`rest`, both the self term and the shifted term are identically $0$, so the visibility ray is skipped with zero bias.

## 5. Shifted-Tile Odd-Parity Bijective Involution

The framebuffer is partitioned into exact disjoint unordered pairs $\{p_A, p_B\}$ via a per-frame shifted $16 \times 16$ tile XOR involution:

1. An even global origin shift $(o_x, o_y) \in \{0, 2, \dots, 14\}^2$ is drawn from `packDice(round + 1, gTick)` so tile boundaries move every frame with zero static grid pattern.
2. Each shifted $16 \times 16$ tile selects an odd-parity XOR mask $(m_x, m_y)$ with $((m_x \oplus m_y) \bmod 2) = 1$ from 16 multi-directional offsets (2–9 px separation).
3. Each threadgroup of `128` threads enumerates the exact `128` canonical leaders whose highest set mask bit $k$ is `0`, pairing `localA` with `localB = localA ^ mask`. Every in-bounds pixel belongs to exactly one thread (zero atomics, zero race conditions, zero warp idling).
4. **Checkerboard (`o.waits`) guarantee:** Because $(o_x, o_y)$ is even and $m_x \oplus m_y$ is odd, every checkerboard waiting pixel (`!turnsAt`) is guaranteed to pair with an active ray-tracing pixel (`turnsAt`). If that pair crosses a surface discontinuity, the waiting pixel falls back to its immediate opposite-parity neighbour `(x ^ 1, y)` with the same visibility-verified reconnection and clamped denominator `max(q, 0.1 * left * lobe)`.
5. **Quality scaling:** 1 pair round at `low`/`normal` (`samples == 1`); 2 independent rounds (`PAIR_SECOND = 0x100` in `samples`) averaged 50/50 at `high`/`ultra` (`samples >= 2`). For `samples > 1`, ray 0's reuse delta `(pairLight - rawInGlow) / many` is applied so rays `1..many-1` are preserved without bias.

## 6. DLSS Ray Reconstruction Guide Contract

When `Pairs` updates `OFF_GLOW` (or `otherAt` + `OFF_GLOW.w` when `o.farOfTop`), the virtual hit distance `away` is updated as the **luminance-weighted harmonic mean** of the self and shifted hit distances:

$$\text{away} = \frac{w_{\text{self}} + w_{\text{other}}}{w_{\text{self}} / \max(t_A, 10^{-3}) + w_{\text{other}} / \max(r_{A \to y_B}, 10^{-3})}$$

This matches `settleGleam`'s harmonic distance convention so sky hits never pull near reflections toward infinity, preserving accurate specular motion vectors and virtual hit distances for `rrdecode.rs`.
