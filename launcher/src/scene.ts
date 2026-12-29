// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
/* ============================================================================
 * Backdrop scenes: NEAT's procedural optical key art, drawn in code (no image
 * files, no third-party art). Every colour comes from the 14 theme tokens, so
 * light and dark palettes alike get a native version.
 *
 *   rays       a beam that meets two planes of glass and fans out, on a grid
 *              with calibration rings, like NEAT's banner (the default)
 *   wavefront  sparse stochastic samples on the left resolving across a
 *              diagonal wavefront into noise-free optical contours
 *   coast      a bay with a skyline under the sky of this very hour: sun and
 *              moon stand where the clock says, and windows light up at dusk
 *   off        the plain page colour
 *
 * (The coast's sky has colours of its own, laid over the theme's.)
 *
 * A backdrop moves for some seconds when it comes up and then rests: each
 * step of it has the whole window drawn again, for as long as the launcher is
 * open. Nothing moves while the game runs, while the window is hidden or behind
 * another, and when the system asks for reduced motion.
 * ============================================================================ */

export type SceneId = 'rays' | 'wavefront' | 'coast' | 'off'

export const SCENES: { id: SceneId; label: string }[] = [
  { id: 'rays', label: 'Optics' },
  { id: 'wavefront', label: 'Wavefront' },
  { id: 'coast', label: 'Coast' },
  { id: 'off', label: 'Off' },
]

const SCENE_KEY = 'neat.scene'
const LEGACY_SCENE_KEY = 'get27.scene'
const W = 1600
const H = 1000

let host: HTMLElement | null = null
let current: SceneId = 'rays'
let pointerFrame = 0
let restTimer = 0
let still = false
/** So long a backdrop moves (milliseconds; shell.css has how). */
const MOVES = 8000

/** Seeded PRNG so procedural geometry stays identical on every launch. */
function rng(seed: number): () => number {
  let s = seed >>> 0
  return () => {
    s = (s + 0x6d2b79f5) >>> 0
    let t = s
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

const f1 = (n: number): string => n.toFixed(1)

let raysCache = ''

function raysSvg(): string {
  if (raysCache) return raysCache

  // Corporate optical precision backdrop matching NEAT's hero banner:
  // coordinate grid + registration crosshairs + concentric calibration rings +
  // translucent render-pass planes + incident-to-refracted ray fan.
  // Positioned in the open space between the Home hero copy and the Play CTA
  // so the focal intersection stays visible at both 1040×700 and 820×700.
  const cx = 925
  const cy = 192

  const gridLines: string[] = []
  for (let x = 80; x < W; x += 80) {
    gridLines.push(`<line x1="${x}" y1="0" x2="${x}" y2="${H}"/>`)
  }
  for (let y = 80; y < H; y += 80) {
    gridLines.push(`<line x1="0" y1="${y}" x2="${W}" y2="${y}"/>`)
  }

  const crosshairs = [
    [640, 80], [960, 80], [1280, 80],
    [640, 320], [1120, 320], [800, 480],
  ].map(([x, y]) => `<path d="M${x - 5} ${y}h10M${x} ${y - 5}v10"/>`).join('')

  const fanTargets: [number, number, boolean][] = [
    [280, 76, false],
    [220, 148, false],
    [180, 224, true],
    [240, 312, false],
    [320, 404, false],
    [430, 496, false],
  ]
  const fanLines = fanTargets
    .map(([ex, ey, major]) =>
      `<line x1="${cx}" y1="${cy}" x2="${ex}" y2="${ey}" stroke-width="${major ? '2.2' : '1.2'}" opacity="${major ? '0.9' : '0.55'}"/>`)
    .join('')

  raysCache = `
    <svg class="scene-svg optics-hero" viewBox="0 0 ${W} ${H}" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
      <defs>
        <radialGradient id="optics-glow" cx="${(cx / W).toFixed(3)}" cy="${(cy / H).toFixed(3)}" r="0.44">
          <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.22"/>
          <stop offset="46%" stop-color="var(--accent)" stop-opacity="0.06"/>
          <stop offset="100%" stop-color="var(--accent)" stop-opacity="0"/>
        </radialGradient>
        <radialGradient id="optics-grid-mask" cx="${(cx / W).toFixed(3)}" cy="${(cy / H).toFixed(3)}" r="0.54">
          <stop offset="0%" stop-color="#ffffff" stop-opacity="0.92"/>
          <stop offset="55%" stop-color="#ffffff" stop-opacity="0.32"/>
          <stop offset="100%" stop-color="#ffffff" stop-opacity="0"/>
        </radialGradient>
        <mask id="grid-fade">
          <rect width="${W}" height="${H}" fill="url(#optics-grid-mask)"/>
        </mask>
        <linearGradient id="optics-beam-in" x1="${W + 20}" y1="-60" x2="${cx}" y2="${cy}" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="var(--fg)" stop-opacity="0.72"/>
          <stop offset="55%" stop-color="var(--fg)" stop-opacity="0.44"/>
          <stop offset="100%" stop-color="var(--accent)" stop-opacity="0.95"/>
        </linearGradient>
        <linearGradient id="optics-fan" x1="${cx}" y1="${cy}" x2="220" y2="240" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.55"/>
          <stop offset="52%" stop-color="var(--accent)" stop-opacity="0.16"/>
          <stop offset="100%" stop-color="var(--accent)" stop-opacity="0"/>
        </linearGradient>
        <linearGradient id="optics-cone" x1="${cx}" y1="${cy}" x2="240" y2="240" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.11"/>
          <stop offset="58%" stop-color="var(--accent)" stop-opacity="0.025"/>
          <stop offset="100%" stop-color="var(--accent)" stop-opacity="0"/>
        </linearGradient>
      </defs>

      <rect width="${W}" height="${H}" fill="url(#optics-glow)" class="optic-bloom"/>

      <g class="optic-layer" style="--depth:0.8" mask="url(#grid-fade)">
        <g stroke="var(--fg)" stroke-opacity="0.06" stroke-width="1">${gridLines.join('')}</g>
        <g stroke="var(--fg)" stroke-opacity="0.22" stroke-width="1">${crosshairs}</g>
      </g>

      <g class="optic-layer" style="--depth:1.6">
        <polygon points="${cx},${cy} 200,56 360,510" fill="url(#optics-cone)"/>
        <circle cx="${cx}" cy="${cy}" r="290" fill="none" stroke="var(--fg)" stroke-opacity="0.075" stroke-width="1" stroke-dasharray="4 9"/>
        <circle cx="${cx}" cy="${cy}" r="210" fill="none" stroke="var(--fg)" stroke-opacity="0.09" stroke-width="1"/>
        <circle cx="${cx}" cy="${cy}" r="138" fill="none" stroke="var(--accent)" stroke-opacity="0.28" stroke-width="1.3"/>
        <circle cx="${cx}" cy="${cy}" r="74" fill="none" stroke="var(--accent)" stroke-opacity="0.20" stroke-width="1" stroke-dasharray="3 6"/>
        <path d="M ${cx} ${cy - 138} A 138 138 0 0 1 ${cx + 138} ${cy}" fill="none" stroke="var(--accent)" stroke-opacity="0.78" stroke-width="2" stroke-linecap="round"/>
      </g>

      <g class="optic-layer" style="--depth:2.4"><g transform="translate(${cx} ${cy})">
        <polygon points="-36,-102 74,-70 74,70 -36,102" fill="var(--fg)" fill-opacity="0.03" stroke="var(--fg)" stroke-opacity="0.18" stroke-width="1.15" transform="translate(28, 0)"/>
        <polygon points="-50,-80 44,-52 44,52 -50,80" fill="var(--accent)" fill-opacity="0.04" stroke="var(--accent)" stroke-opacity="0.32" stroke-width="1.15" transform="translate(-12, 0)"/>
      </g></g>

      <g class="optic-layer" style="--depth:3.2">
        <line x1="${W + 20}" y1="-60" x2="${cx}" y2="${cy}" stroke="var(--fg)" stroke-opacity="0.09" stroke-width="11"/>
        <line x1="${W + 20}" y1="-60" x2="${cx}" y2="${cy}" stroke="url(#optics-beam-in)" stroke-width="2.2"/>
        <line x1="${W + 20}" y1="-8" x2="${cx + 52}" y2="${cy - 18}" stroke="var(--fg)" stroke-opacity="0.15" stroke-width="1" stroke-dasharray="4 7"/>
        <g stroke="url(#optics-fan)">${fanLines}</g>
      </g>

      <g class="optic-layer" style="--depth:3.8">
        <circle cx="${cx}" cy="${cy}" r="14" fill="var(--bg)" stroke="var(--accent)" stroke-width="1.6"/>
        <circle cx="${cx}" cy="${cy}" r="5.5" fill="var(--accent)" class="optic-focus-core"/>
        <circle cx="${cx}" cy="${cy}" r="2" fill="var(--fg)"/>
        <circle cx="${cx - 138}" cy="${cy + 6}" r="3.5" fill="var(--bg)" stroke="var(--accent)" stroke-opacity="0.8" stroke-width="1.3"/>
        <circle cx="${cx + 128}" cy="${cy - 46}" r="3.5" fill="var(--bg)" stroke="var(--fg)" stroke-opacity="0.65" stroke-width="1.3"/>
      </g>
    </svg>`
  return raysCache
}

let wavefrontCache = ''

function wavefrontSvg(): string {
  if (wavefrontCache) return wavefrontCache

  const r = rng(2027)
  // Diagonal reconstruction boundary: raw stochastic samples on upper-left,
  // smooth reconstructed optical curves on lower-right.
  const dots: string[] = []
  for (let i = 0; i < 240; i++) {
    const x = r() * W
    const y = r() * H
    // Diagonal split: x * 0.55 + y < 860 is the raw-sample region
    const dist = 880 - (x * 0.52 + y)
    if (dist < -40) continue
    const edgeFade = Math.max(0.08, Math.min(0.65, dist / 420))
    const rad = r() < 0.14 ? 1.7 : 0.9 + r() * 0.6
    dots.push(`<circle cx="${f1(x)}" cy="${f1(y)}" r="${f1(rad)}" fill-opacity="${edgeFade.toFixed(2)}"/>`)
  }

  // Smooth reconstructed curves on the right side
  const curves: string[] = []
  const centers = [
    { x: 1220, y: 310, rings: 18 },
    { x: 1460, y: 840, rings: 12 },
  ]
  centers.forEach((c, ci) => {
    const waves = Array.from({ length: 3 }, (_, k) => ({ k: k + 2, a: 0.03 + r() * 0.05, p: r() * Math.PI * 2 }))
    const rings = Array.from({ length: c.rings }, (_, i) => {
      const base = 36 + i * 36
      let d = ''
      for (let s = 0; s <= 96; s++) {
        const t = (s / 96) * Math.PI * 2
        let rad = base
        for (const w of waves) rad += base * w.a * Math.sin(w.k * t + w.p + i * 0.08)
        d += `${s === 0 ? 'M' : 'L'}${f1(c.x + Math.cos(t) * rad)},${f1(c.y + Math.sin(t) * rad * 0.84)}`
      }
      return `<path d="${d}Z" class="${i % 5 === 4 ? 'major' : ''}"/>`
    }).join('')
    curves.push(`<g class="contour-set contour-${ci}">${rings}</g>`)
  })

  wavefrontCache = `
    <svg class="scene-svg" viewBox="0 0 ${W} ${H}" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
      <defs>
        <radialGradient id="neat-wf-glow" cx="0.5" cy="0.5" r="0.5">
          <stop offset="0" class="optic-glow-core"/>
          <stop offset="1" class="optic-glow-edge"/>
        </radialGradient>
        <clipPath id="neat-wf-clean">
          <polygon points="1600,0 1600,1000 0,1000 0,880 1600,48"/>
        </clipPath>
      </defs>
      <circle cx="1220" cy="310" r="500" fill="url(#neat-wf-glow)" class="optic-bloom"/>
      <g class="wavefront-samples">${dots.join('')}</g>
      <g class="contours" clip-path="url(#neat-wf-clean)">${curves.join('')}</g>
      <line x1="0" y1="880" x2="1600" y2="48" class="wavefront-sweep"/>
    </svg>`
  return wavefrontCache
}

type Rgb = [number, number, number]

/** The sky over a day: the hour, its colour overhead and at the horizon. */
const SKY: [number, Rgb, Rgb][] = [
  [0, [10, 15, 38], [28, 36, 74]],
  [5, [22, 26, 64], [92, 66, 112]],
  [6.4, [58, 74, 134], [246, 150, 108]],
  [8.5, [48, 112, 172], [166, 210, 226]],
  [13, [40, 118, 184], [172, 220, 232]],
  [16.5, [58, 100, 166], [246, 196, 128]],
  [18.2, [66, 44, 112], [255, 116, 92]],
  [19.4, [30, 26, 74], [150, 66, 128]],
  [21, [12, 17, 44], [40, 44, 92]],
  [24, [10, 15, 38], [28, 36, 74]],
]
const [RISES, SETS] = [6, 18.6]
const SEA = 318

function skyAt(hour: number): { high: Rgb; low: Rgb } {
  const next = Math.max(1, SKY.findIndex(([at]) => at >= hour))
  const [[from, ...a], [to, ...b]] = [SKY[next - 1], SKY[next]]
  const part = (hour - from) / (to - from)
  const mix = (x: Rgb, y: Rgb) => x.map((v, i) => Math.round(v + (y[i] - v) * part)) as Rgb
  return { high: mix(a[0], b[0]), low: mix(a[1], b[1]) }
}

/** The bay at an hour of the day (0 to 24). */
export function coastSvg(hour: number): string {
  const { high, low } = skyAt(hour)
  const rgb = (c: Rgb) => `rgb(${c.join(' ')})`
  const day = hour > RISES && hour < SETS
  // How dark it is, from 0 by day to 1 at night, which is when windows and stars are seen.
  const dark = Math.min(1, Math.max(0, day ? 1 - Math.min(hour - RISES, SETS - hour) / 0.9 : 0.55 + Math.min(Math.abs(hour - SETS), Math.abs(hour - RISES)) / 1.6))
  const along = day ? (hour - RISES) / (SETS - RISES) : ((hour - SETS + 24) % 24) / (24 - SETS + RISES)
  const sunX = 1500 - along * 640
  const sunY = SEA + 14 - Math.sin(along * Math.PI) * (day ? 262 : 230)
  const r = rng(41)

  const stars = Array.from({ length: 110 }, () => {
    const [x, y, size] = [r() * W, r() * (SEA - 60), 0.5 + r() * 0.9]
    return `<circle cx="${f1(x)}" cy="${f1(y)}" r="${f1(size)}" fill-opacity="${(0.25 + r() * 0.7).toFixed(2)}"/>`
  }).join('')

  // Two rows of houses, the far one paler, with windows in the near one.
  const row = (least: number, most: number, width: number) => {
    const houses: { x: number; w: number; top: number }[] = []
    for (let x = 520; x < W + 20; ) {
      const w = width * (0.6 + r() * 0.9)
      // (Highest around the middle of the bay.)
      const near = Math.exp(-(((x - 1290) / 260) ** 2))
      const shore = Math.min(1, (x - 500) / 420)
      houses.push({ x, w, top: SEA - shore * (least + r() * (most - least) * (0.25 + near)) - 2 })
      x += w + (r() < 0.3 ? 5 + r() * 16 : 1)
    }
    return houses
  }
  const far = row(16, 118, 34).map(({ x, w, top }) => `<rect x="${f1(x)}" y="${f1(top)}" width="${f1(w)}" height="${f1(SEA - top)}"/>`).join('')
  const near = row(10, 164, 27)
  const windows: string[] = []
  const houses = near.map(({ x, w, top }) => {
    for (let y = top + 6; y < SEA - 7; y += 6.5) {
      for (let at = x + 4; at < x + w - 5; at += 5.5) {
        if (r() < 0.34) windows.push(`<rect x="${f1(at)}" y="${f1(y)}" width="2.4" height="3" fill-opacity="${(0.35 + r() * 0.65).toFixed(2)}"/>`)
      }
    }
    const mast = r() < 0.18 ? `<path d="M${f1(x + w / 2)},${f1(top)}v${f1(-9 - r() * 15)}" class="coast-mast"/>` : ''
    return `<rect x="${f1(x)}" y="${f1(top)}" width="${f1(w)}" height="${f1(SEA - top + 1)}"/>${mast}`
  }).join('')

  // What the water throws back: short strokes, wider the nearer they are.
  const glints = Array.from({ length: 46 }, (_, i) => {
    const down = (i / 46) ** 1.5
    const y = SEA + 5 + down * 420
    const w = (12 + down * 150) * (0.4 + r())
    return `<path d="M${f1(sunX - w / 2 + (r() - 0.5) * (18 + down * 130))},${f1(y)}h${f1(w)}" opacity="${((1 - down) * (0.35 + r() * 0.5)).toFixed(2)}" style="animation-delay:${f1(r() * 1.9)}s"/>`
  }).join('')
  const waves = Array.from({ length: 60 }, () => {
    const down = r()
    return `<path d="M${f1(r() * W)},${f1(SEA + 8 + down * down * 640)}h${f1(20 + down * 130)}" stroke-opacity="${(0.08 + r() * 0.22).toFixed(2)}"/>`
  }).join('')

  // Palms in front, each leaf a curve from the crown.
  const palm = (x: number, ground: number, tall: number, lean: number) => {
    const [tx, ty] = [x + lean, ground - tall]
    const leaves = Array.from({ length: 11 }, (_, i) => {
      const angle = Math.PI * (1.12 - (i / 10) * 1.24)
      const long = tall * (0.3 + r() * 0.09)
      const [ex, ey] = [tx + Math.cos(angle) * long, ty - Math.sin(angle) * long * 0.62 + long * 0.42]
      const [cx, cy] = [tx + Math.cos(angle) * long * 0.62, ty - Math.sin(angle) * long * 0.75 - long * 0.16]
      return `<path d="M${f1(tx)},${f1(ty)}Q${f1(cx)},${f1(cy)} ${f1(ex)},${f1(ey)}Q${f1(cx)},${f1(cy + long * 0.17)} ${f1(tx)},${f1(ty + 2)}Z"/>`
    }).join('')
    const trunk = `M${f1(x - 5)},${ground}Q${f1(x + lean * 0.35)},${f1(ground - tall * 0.55)} ${f1(tx - 2)},${f1(ty)}h4Q${f1(x + lean * 0.35 + 7)},${f1(ground - tall * 0.55)} ${f1(x + 6)},${ground}Z`
    return `<g class="coast-palm" style="transform-origin:${f1(x)}px ${ground}px"><path d="${trunk}"/>${leaves}</g>`
  }

  return `
    <svg class="scene-svg coast" viewBox="0 0 ${W} ${H}" preserveAspectRatio="xMidYMin slice" aria-hidden="true"
      style="--high:${rgb(high)};--low:${rgb(low)};--dark:${dark.toFixed(2)}">
      <defs>
        <linearGradient id="coast-sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" class="coast-high"/><stop offset="1" class="coast-low"/></linearGradient>
        <linearGradient id="coast-sea" x1="0" y1="0" x2="0" y2="1"><stop offset="0" class="coast-low"/><stop offset="0.5" class="coast-high"/></linearGradient>
        <radialGradient id="coast-glow"><stop offset="0" class="coast-glow-in"/><stop offset="1" class="coast-glow-out"/></radialGradient>
        <clipPath id="coast-above"><rect width="${W}" height="${SEA}"/></clipPath>
      </defs>
      <g class="optic-layer" style="--depth:0.4">
        <rect x="-40" y="-40" width="${W + 80}" height="${SEA + 41}" fill="url(#coast-sky)"/>
        <g class="coast-stars">${stars}</g>
        <g clip-path="url(#coast-above)">
          <circle cx="${f1(sunX)}" cy="${f1(sunY)}" r="${day ? 330 : 190}" fill="url(#coast-glow)"/>
          <circle cx="${f1(sunX)}" cy="${f1(sunY)}" r="${day ? 34 : 19}" class="${day ? 'coast-sun' : 'coast-moon'}"/>
        </g>
      </g>
      <g class="optic-layer" style="--depth:1">
        <g class="coast-far">${far}</g>
      </g>
      <g class="optic-layer" style="--depth:1.6">
        <g class="coast-near">${houses}</g>
        <g class="coast-windows">${windows.join('')}</g>
      </g>
      <rect x="-40" y="${SEA}" width="${W + 80}" height="${H - SEA + 40}" fill="url(#coast-sea)"/>
      <g class="coast-waves">${waves}</g>
      <g class="coast-glints">${glints}</g>
      <g class="optic-layer coast-front" style="--depth:4">
        ${palm(884, 420, 292, 26)}${palm(934, 430, 214, -20)}${palm(1572, 440, 372, -40)}
      </g>
    </svg>`
}

function hourNow(): number {
  const now = new Date()
  return now.getHours() + now.getMinutes() / 60
}

export function readScene(): SceneId {
  try {
    const value = localStorage.getItem(SCENE_KEY)
    if (value && SCENES.some(s => s.id === value)) return value as SceneId
    const legacy = localStorage.getItem(LEGACY_SCENE_KEY)
    if (legacy === 'off') return 'off'
    return 'rays'
  } catch {
    return 'rays'
  }
}

export function setScene(id: SceneId): void {
  try {
    localStorage.setItem(SCENE_KEY, id)
  } catch {
    // storage unavailable: the choice lasts for this session only
  }
  current = id
  draw()
  if (!still) stir()
}

function draw(): void {
  if (!host) return
  host.dataset.scene = current
  host.innerHTML = current === 'coast' ? coastSvg(hourNow()) : current === 'rays' ? raysSvg() : current === 'wavefront' ? wavefrontSvg() : ''
}

/** Shifts optical layers subtly with the pointer, at most once a frame. */
function onPointer(event: PointerEvent): void {
  if (!host || pointerFrame || !host.classList.contains('is-moving')) return
  const x = event.clientX / window.innerWidth - 0.5
  const y = event.clientY / window.innerHeight - 0.5
  pointerFrame = requestAnimationFrame(() => {
    pointerFrame = 0
    host?.style.setProperty('--px', x.toFixed(3))
    host?.style.setProperty('--py', y.toFixed(3))
  })
}

function rest(): void {
  window.clearTimeout(restTimer)
  host?.classList.remove('is-moving')
}

/** It moves, for a while. */
function stir(): void {
  window.clearTimeout(restTimer)
  host?.classList.add('is-moving')
  restTimer = window.setTimeout(rest, MOVES)
}

export function mountScene(target: HTMLElement): void {
  host = target
  current = readScene()
  draw()
  stir()
  window.addEventListener('pointermove', onPointer, { passive: true })
  // (Behind another window, the game's too where it was started without the launcher, nobody sees it move.)
  for (const [event, away] of [['blur', true], ['focus', false]] as const) {
    window.addEventListener(event, () => {
      document.documentElement.classList.toggle('is-away', away)
      if (!away && !still) stir()
    })
  }
  document.addEventListener('visibilitychange', () => {
    host?.classList.toggle('is-hidden', document.hidden)
    if (!document.hidden && current === 'coast') draw()
  })
  // The sun moves on.
  window.setInterval(() => {
    if (current === 'coast' && !document.hidden && !still) draw()
  }, 5 * 60_000)
}

/** Stops every animation (the game is running, or the scene sits behind a page). */
export function setSceneStill(now: boolean): void {
  if (now === still) return
  still = now
  if (still) rest()
  else stir()
}
