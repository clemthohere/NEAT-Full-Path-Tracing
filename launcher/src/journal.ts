// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
/* The journal: what each session was like, what changed since the one before, and what to do about it. The figures come from the game's own log
 * (`src-tauri/src/journal.rs`); nothing here is measured or guessed by the launcher. */
import type { Session, Values } from './types'

/** What the journal has to know of the launcher. */
export interface JournalHost {
  esc(value: unknown): string
  /** A setting's or launch option's name, and one of its values in words. */
  label(key: string): string
  choice(key: string, value: unknown): string
  /** The value that counts now, with the default spelled out where it is known. */
  value(key: string): string
  /** What a value stands for: the default spelled out where it is known. */
  effective(key: string, value: string): string
  choices(key: string): string[]
  /** What is set now, as a session has it. */
  now(): { settings: Values; launch: Record<string, unknown> }
  defaultLaunch(key: string): unknown
  icons: Record<string, string>
  /** Whether this card makes frames with DLSS. */
  dlssFrames: boolean
}

export interface Change {
  key: string
  from: string
  to: string
}

export interface Advice {
  title: string
  why: string
  /** What Apply sets. */
  set?: Record<string, string>
  /** Or a button of the launcher's own. */
  button?: { label: string; attribute: string }
}

/** What differs between two sets of settings, in words. The launcher's own options only count where both know them. */
export function differences(
  before: { settings: Values; launch: Record<string, unknown> | null },
  after: { settings: Values; launch: Record<string, unknown> | null },
  host: JournalHost,
): Change[] {
  const found: Change[] = []
  const add = (key: string, a: unknown, b: unknown) => {
    if (String(a) !== String(b)) found.push({ key, from: host.choice(key, a), to: host.choice(key, b) })
  }
  for (const key of new Set([...Object.keys(before.settings), ...Object.keys(after.settings)])) {
    const of = (values: Values) => host.effective(key, values[key] ?? 'default')
    add(key, of(before.settings), of(after.settings))
  }
  if (before.launch && after.launch) {
    for (const key of new Set([...Object.keys(before.launch), ...Object.keys(after.launch)])) {
      const of = (launch: Record<string, unknown>) => (key in launch ? launch[key] : host.defaultLaunch(key))
      add(key, of(before.launch), of(after.launch))
    }
  }
  return found
}

/** One step from a value towards the start (-1) or the end (1) of a setting's choices. */
function step(key: string, by: number, host: JournalHost): string | undefined {
  const choices = host.choices(key)
  const at = choices.indexOf(host.value(key))
  return at < 0 ? undefined : choices[at + by]
}

const share = (part: number) => `${Math.round(part * 100)}%`

/** What costs the card most after path tracing and the upscaler, the dearest first. */
const HEAVY = [
  'global_illumination_quality',
  'reflection_quality',
  'rt_local_shadows',
  'rt_directional_shadows',
  'volumetrics_quality',
  'water_quality',
]

/** What the last session says about the settings, the most useful first. */
export function advise(session: Session, host: JournalHost): Advice[] {
  const found: Advice[] = []
  if (session.end !== 'ended') {
    found.push({
      title: session.end === 'card' ? 'The graphics card stopped answering' : 'The game broke off',
      why: 'The log says where. If it happens again, report it with the log and what you did last.',
      button: { label: 'Open Logs Folder', attribute: 'data-action="open-logs"' },
    })
  }
  if (!session.fps) return found
  const wanted = Number(host.value('frame_rate')) || 60
  const { fps, card } = session
  const drew = `The game drew ${fps.toFixed(0)} of the ${wanted} frames a second that you allow`
  const set = (key: string, value: string | undefined, why: string, more: Record<string, string> = {}) => {
    if (value === undefined) return
    found.push({ title: `${host.label(key)}: ${host.choice(key, host.value(key))} → ${host.choice(key, value)}`, why, set: { [key]: value, ...more } })
  }

  if (session.memory && session.memory[0] > session.memory[1] * 0.94) {
    const [most, room] = session.memory
    set(
      'texture_detail',
      step('texture_detail', 1, host),
      `The card's memory was nearly full: ${(most / 1024).toFixed(1)} of ${(room / 1024).toFixed(1)} GiB. Past that the game stutters.`,
    )
  }

  const upscaler = host.value('upscaler')
  const generated = host.value('frame_generation')
  if (fps < wanted * 0.9 && card !== null && card >= 0.9) {
    const why = `${drew}, and the card was busy ${share(card)} of the time.`
    const heavy = HEAVY.find(key => host.value(key) === 'ultra')
    if (upscaler === 'dlss' && host.value('path_tracing') !== 'off') set('path_tracing', step('path_tracing', -1, host), why)
    else if (upscaler === 'off') set('upscaler', 'dlss', `${why} DLSS draws fewer pixels and fills in the rest.`, { upscaler_mode: 'quality' })
    else if (['native', 'ultra quality', 'quality', 'balanced'].includes(host.value('upscaler_mode'))) {
      set('upscaler_mode', step('upscaler_mode', 1, host), `${why} The next mode draws fewer pixels.`)
    } else if (heavy) set(heavy, 'high', why)
  } else if (fps < wanted * 0.9 && card !== null && card < 0.8) {
    const why = `${drew}, but the card was only busy ${share(card)} of the time: the processor is the limit.`
    const crowd = ['traffic_density', 'crowd_density'].find(key => Number.parseInt(host.value(key), 10) > 75)
    if (crowd) set(crowd, '75%', why)
  } else if (fps >= wanted * 0.97 && card !== null && card < 0.7) {
    const why = `It held ${wanted} frames a second with ${share(1 - card)} of the card's time to spare.`
    const mode = host.value('upscaler_mode')
    if (upscaler !== 'off' && ['performance', 'balanced', 'ultra performance'].includes(mode)) {
      set('upscaler_mode', step('upscaler_mode', -1, host), `${why} A sharper picture fits in.`)
    } else if (upscaler === 'dlss' && host.value('path_tracing') === 'off') {
      set('path_tracing', 'light', `${why} Light from real rays may fit in.`)
    }
  }
  if (fps < wanted * 0.9 && fps >= 30 && ['off', 'default'].includes(generated) && upscaler !== 'off') {
    set('frame_generation', '2x', `Shows a made picture between two drawn ones, so ${fps.toFixed(0)} looks like ${(fps * 2).toFixed(0)}. Controls get no quicker.`, {
      frame_generator: host.dlssFrames ? 'dlss' : 'xess',
    })
  }
  if (session.low < fps * 0.6 && (session.longFrames ?? 0) > (session.played / 60) * 10) {
    found.push({
      title: 'Compile what the game met',
      why: `Every hundredth frame took ${(1000 / session.low).toFixed(0)} ms or more. New places build pipelines while you play; built ahead they no longer stop the picture.`,
      button: { label: 'Compile Pipelines', attribute: 'data-process="pipelines"' },
    })
  }
  return found.slice(0, 3)
}

/** Pictures shown for each that the game draws. */
function shownEach(session: Session): number {
  const factor = Number.parseInt(session.settings.frame_generation ?? '', 10)
  return Number.isFinite(factor) ? factor : 1
}

export function duration(seconds: number): string {
  const minutes = Math.round(seconds / 60)
  if (minutes < 1) return `${seconds} s`
  return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${String(minutes % 60).padStart(2, '0')} min`
}

export function when(began: number): string {
  const date = new Date(began)
  const day = (of: Date) => new Date(of.getFullYear(), of.getMonth(), of.getDate()).getTime()
  const days = Math.round((day(new Date()) - day(date)) / 86_400_000)
  const time = date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
  const name = days === 0 ? 'Today' : days === 1 ? 'Yesterday' : date.toLocaleDateString([], { day: 'numeric', month: 'short' })
  return `${name}, ${time}`
}

/* ---- The curve ------------------------------------------------------------------------------------------------------------------------ */

const WIDE = 920
const TALL = 210
const [LEFT, RIGHT, TOP, FOOT] = [34, 8, 10, 22]

function nice(most: number): number {
  return [30, 40, 60, 80, 120, 160, 240, 320, 480].find(n => n >= most * 1.08) ?? Math.ceil(most / 100) * 100
}

function points(session: Session): { x: number; y: number; fps: number; at: number }[] {
  const top = nice(Math.max(...session.curve))
  const room = WIDE - LEFT - RIGHT
  return session.curve.map((fps, n) => ({
    x: LEFT + (session.curve.length < 2 ? room / 2 : (room * n) / (session.curve.length - 1)),
    y: TOP + (TALL - TOP - FOOT) * (1 - fps / top),
    fps,
    at: (session.played * (n + 0.5)) / session.curve.length,
  }))
}

/** Frames a second over the session, as an SVG. */
export function curveSvg(session: Session): string {
  if (session.curve.length < 2) return ''
  const all = points(session)
  const top = nice(Math.max(...session.curve))
  const floor = TALL - FOOT
  const line = all.map(({ x, y }, n) => `${n ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)}`).join('')
  const rows = [0, 0.5, 1].map(part => {
    const y = floor - (floor - TOP) * part
    return `<line class="curve-grid" x1="${LEFT}" x2="${WIDE - RIGHT}" y1="${y}" y2="${y}"/><text class="curve-tick" x="${LEFT - 8}" y="${y + 4}" text-anchor="end">${top * part}</text>`
  })
  const times = [0, 0.5, 1].map(part => {
    const anchor = part === 0 ? 'start' : part === 1 ? 'end' : 'middle'
    const x = LEFT + (WIDE - LEFT - RIGHT) * part
    return `<text class="curve-tick" x="${x}" y="${TALL - 5}" text-anchor="${anchor}">${part ? duration(Math.round(session.played * part)) : 'Start'}</text>`
  })
  return `
    <svg class="curve" viewBox="0 0 ${WIDE} ${TALL}" role="img" aria-label="Average frame rate over session: ${session.fps.toFixed(0)} fps">
      <defs>
        <linearGradient id="journal-curve-grad" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.28"/>
          <stop offset="100%" stop-color="var(--accent)" stop-opacity="0.01"/>
        </linearGradient>
      </defs>
      ${rows.join('')}${times.join('')}
      <path class="curve-fill" d="${line}L${all.at(-1)!.x},${floor}L${all[0].x},${floor}Z" fill="url(#journal-curve-grad)"/>
      <path class="curve-line" d="${line}"/>
      <line class="curve-cross" x1="0" x2="0" y1="${TOP}" y2="${floor}" hidden/>
      <circle class="curve-dot" r="4.5" hidden/>
    </svg>`
}

/** The cross and the words under the pointer. */
export function hoverCurve(host: HTMLElement, session: Session, clientX: number | null): void {
  const svg = host.querySelector<SVGSVGElement>('.curve')
  const tip = host.querySelector<HTMLElement>('.curve-tip')
  if (!svg || !tip) return
  const [cross, dot] = [svg.querySelector('.curve-cross')!, svg.querySelector('.curve-dot')!]
  const box = svg.getBoundingClientRect()
  tip.hidden = clientX === null
  cross.toggleAttribute('hidden', clientX === null)
  dot.toggleAttribute('hidden', clientX === null)
  if (clientX === null) return
  const x = ((clientX - box.left) / box.width) * WIDE
  const near = points(session).reduce((a, b) => (Math.abs(b.x - x) < Math.abs(a.x - x) ? b : a))
  cross.setAttribute('x1', String(near.x))
  cross.setAttribute('x2', String(near.x))
  dot.setAttribute('cx', String(near.x))
  dot.setAttribute('cy', String(near.y))
  tip.textContent = `${near.fps.toFixed(0)} fps after ${duration(Math.round(near.at))}`
  const part = near.x / WIDE
  tip.style.left = `${part * 100}%`
  tip.style.transform = `translateX(${part < 0.12 ? '0' : part > 0.88 ? '-100%' : '-50%'})`
}

/* ---- The page ------------------------------------------------------------------------------------------------------------------------- */

const ENDS = { ended: 'Ended', card: 'Card stopped', crash: 'Broke off' }

function tile(label: string, value: string, unit: string, below: string): string {
  return `<div class="journal-tile"><span class="journal-tile-label">${label}</span><span class="journal-tile-value">${value}<small>${unit}</small></span><span class="journal-tile-below">${below}</span></div>`
}

/** `+8 than before`, for a figure of two sessions. */
function against(now: number, before: number | undefined, unit: string, digits = 0): string {
  if (before === undefined) return ''
  const by = now - before
  if (Math.abs(by) < 0.5 / 10 ** digits) return 'unchanged'
  return `${by > 0 ? '+' : '−'}${Math.abs(by).toFixed(digits)} ${unit} vs. previous`
}

function tiles(session: Session, before: Session | undefined): string {
  if (!session.fps) return '<p class="journal-none">Session ended before frame timing could be recorded.</p>'
  const other = before?.fps && before.older === session.older ? before : undefined
  const each = shownEach(session)
  const memory = session.memory
  return `
    <div class="journal-tiles">
      ${tile('Average FPS', session.fps.toFixed(0), 'fps', each > 1 ? `${(session.fps * each).toFixed(0)} fps output (${each}× FG)` : against(session.fps, other?.fps, 'fps'))}
      ${tile('1% Lows', session.low.toFixed(0), 'fps', against(session.low, other?.low, 'fps'))}
      ${tile('Worst Frame', session.longest.toFixed(0), 'ms', session.longFrames === null ? '' : `${session.longFrames.toLocaleString()} ${session.longFrames === 1 ? 'hitch' : 'hitches'} > 1.5× median`)}
      ${memory ? tile('Peak VRAM', (memory[0] / 1024).toFixed(1), 'GiB', `of ${(memory[1] / 1024).toFixed(1)} GiB available`) : ''}
      ${session.card !== null ? tile('GPU Load', String(Math.round(session.card * 100)), '%', session.card >= 0.9 ? 'GPU-bound' : 'GPU headroom available') : ''}
    </div>`
}

/** What changed since the session before, and what came of it. */
function changes(session: Session, before: Session | undefined, host: JournalHost): string {
  if (!before) return ''
  if (before.older !== session.older) return '<p class="journal-line">Previous session used the legacy compatibility layer, so timings are not directly comparable.</p>'
  const found = differences(before, session, host)
  if (!found.length) return '<p class="journal-line">Same configuration as the previous session.</p>'
  let came = ''
  if (session.fps && before.fps) {
    const by = session.fps - before.fps
    const what = found.length === 1 ? 'With this change' : `With these ${found.length} changes`
    came =
      Math.abs(by) < before.fps * 0.03
        ? `${what}, average frame rate stayed essentially unchanged.`
        : `${what}, average frame rate shifted by ${by > 0 ? '+' : '−'}${Math.abs(by).toFixed(0)} fps (${before.fps.toFixed(0)} → ${session.fps.toFixed(0)} fps). Scene and weather also vary.`
  }
  const few = found.slice(0, 8)
  return `
    <div class="journal-changes">
      <h3>Changed since last session</h3>
      <ul>${few.map(one => `<li><span>${host.esc(host.label(one.key))}</span> <b>${host.esc(one.from)} → ${host.esc(one.to)}</b></li>`).join('')}${found.length > few.length ? `<li>and ${found.length - few.length} more</li>` : ''}</ul>
      ${came ? `<p class="journal-line">${came}</p>` : ''}
    </div>`
}

/** Where there is nothing to press. */
function contentment(session: Session, host: JournalHost): string {
  if (!session.fps) return 'Nothing was measured.'
  const wanted = Number(host.value('frame_rate')) || 60
  if (session.fps >= wanted * 0.95) return `Nothing. It held the ${wanted} frames a second that you allow.`
  if (session.card !== null && session.card >= 0.9) {
    return `The game drew ${session.fps.toFixed(0)} of the ${wanted} frames a second that you allow, and the card is the limit. What is left to turn down is a matter of taste, under Settings → Quality.`
  }
  return `The game drew ${session.fps.toFixed(0)} of the ${wanted} frames a second that you allow.`
}

function advice(session: Session, host: JournalHost): string {
  const since = differences(session, host.now(), host)
  if (since.length) {
    const names = since.slice(0, 3).map(one => host.label(one.key)).join(', ')
    return `<p class="journal-line">You changed ${host.esc(names)}${since.length > 3 ? ` and ${since.length - 3} more` : ''} since. The next session shows what that brings.</p>`
  }
  const found = advise(session, host)
  if (!found.length) {
    return `<p class="journal-line">${contentment(session, host)}</p>`
  }
  return found
    .map(
      (one, n) => `
      <div class="advice-row">
        <div class="advice-copy"><strong>${host.esc(one.title)}</strong><p>${host.esc(one.why)}</p></div>
        ${one.button ? `<button type="button" class="btn sm" ${one.button.attribute}><span>${one.button.label}</span></button>` : `<button type="button" class="btn sm primary" data-advice="${n}"><span>Apply</span></button>`}
      </div>`,
    )
    .join('')
}

function row(session: Session, chosen: boolean, host: JournalHost): string {
  const bad = session.end !== 'ended'
  return `
    <button type="button" class="journal-row" role="row" data-session="${session.began}" aria-pressed="${chosen}">
      <span role="cell">${host.esc(when(session.began))}</span>
      <span role="cell">${duration(session.played || session.seconds)}</span>
      <span role="cell">${session.fps ? `${session.fps.toFixed(0)} fps` : '–'}</span>
      <span role="cell">${session.fps ? `${session.low.toFixed(0)} fps` : '–'}</span>
      <span role="cell" class="journal-end${bad ? ' is-bad' : ''}">${bad ? host.icons.alert : ''}${ENDS[session.end]}</span>
    </button>`
}

export function renderJournal(sessions: Session[], chosen: number | null, host: JournalHost): string {
  if (!sessions.length) {
    return `
      <section class="glass journal-empty">
        <h2 class="section-title">No session yet</h2>
        <p>Play for a minute. When you come back, this page shows how fast the game ran, what a changed setting brought, and what to turn up or down.</p>
      </section>`
  }
  const at = Math.max(0, sessions.findIndex(one => one.began === (chosen ?? sessions.at(-1)!.began)))
  const session = sessions[at]
  const before = sessions[at - 1]
  const latest = at === sessions.length - 1
  const played = sessions.reduce((sum, one) => sum + one.played, 0)
  return `
    <section class="glass journal-card">
      <div class="journal-head">
        <h2 class="section-title">${latest ? 'Last session' : host.esc(when(session.began))}</h2>
        <span>${latest ? `${host.esc(when(session.began))} · ` : ''}${duration(session.played)} of play</span>
      </div>
      ${tiles(session, before)}
      ${session.curve.length > 1 ? `<div class="journal-curve" data-curve="${session.began}">${curveSvg(session)}<span class="curve-tip" hidden></span></div>` : ''}
      ${changes(session, before, host)}
    </section>
    ${latest ? `<section class="glass journal-card"><div class="journal-head"><h2 class="section-title">What to do about it</h2></div>${advice(session, host)}</section>` : ''}
    <section class="glass journal-card">
      <div class="journal-head">
        <h2 class="section-title">All sessions</h2>
        <span>${sessions.length} · ${duration(played)} of play</span>
      </div>
      <div class="journal-table" role="table" aria-label="All sessions">
        <div class="journal-row is-head" role="row"><span role="columnheader">When</span><span role="columnheader">Played</span><span role="columnheader">Frame rate</span><span role="columnheader">1% lows</span><span role="columnheader">End</span></div>
        ${[...sessions].reverse().map(one => row(one, one === session, host)).join('')}
      </div>
    </section>`
}

/** Home's line about the last session, with its curve in small. */
export function renderLastSession(session: Session | undefined, host: JournalHost): string {
  if (!session?.fps) return ''
  const same = !differences(session, host.now(), host).length
  const found = same ? advise(session, host).filter(one => one.set).length : 0
  const all = points(session)
  const line = all.map(({ x, y }, n) => `${n ? 'L' : 'M'}${x.toFixed(0)},${y.toFixed(0)}`).join('')
  return `
    <button type="button" class="last-session glass" data-tab="Journal" title="Open the journal">
      <span class="last-session-copy">
        <strong>Last session</strong>
        <span>${host.esc(when(session.began))} · ${duration(session.played)} · ${session.fps.toFixed(0)} fps, 1% lows ${session.low.toFixed(0)}</span>
      </span>
      <svg viewBox="${LEFT} 0 ${WIDE - LEFT - RIGHT} ${TALL}" preserveAspectRatio="none" aria-hidden="true"><path class="curve-line" d="${line}"/></svg>
      <span class="last-session-more">${found ? `${found} ${found === 1 ? 'suggestion' : 'suggestions'}` : 'Journal'}${host.icons.arrowRight}</span>
    </button>`
}
