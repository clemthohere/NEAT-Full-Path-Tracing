// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
/* The launcher from the couch: a controller moves the focus, presses, turns pages and starts the game. It listens only while the launcher has the
 * focus and the game does not run, and a move of the mouse ends it. */

export interface CouchHost {
  /** The next page (1) or the one before (-1), and the same for the tabs in a page. */
  page(by: number): void
  section(by: number): void
  play(): void
  back(): void
  /** Where the focus may go: a drawer that is open, or everything. */
  layer(): HTMLElement
  /** Whether the pages take nothing from the controller for a moment. */
  busy(): boolean
  /** Whether the controller is the game's now. */
  playing(): boolean
}

const KEY = 'neat.couch'
/** The buttons as browsers number them. */
const [SOUTH, EAST, L1, R1, L2, R2, MENU, UP, DOWN, LEFT, RIGHT] = [0, 1, 4, 5, 6, 7, 9, 12, 13, 14, 15]
const [REPEATS_AFTER, REPEATS_EACH, HOLD] = [380, 95, 650]

export function couchAllowed(): boolean {
  try {
    return localStorage.getItem(KEY) !== '0'
  } catch {
    return true
  }
}

export function allowCouch(on: boolean): void {
  try {
    localStorage.setItem(KEY, on ? '1' : '0')
  } catch {
    // storage unavailable: the choice lasts for this session only
  }
  if (on) begin()
  else leave()
}

let host: CouchHost
let running = false
let woken = false
let place: DOMRect | undefined
/** Since when each button is down, and when it last counted. */
const down = new Map<number, { since: number; last: number }>()

function leave(): void {
  document.documentElement.classList.remove('is-couch')
}

function enter(id: string): void {
  const root = document.documentElement
  root.dataset.pad = /054c|dualsense|dualshock|playstation|wireless controller/i.test(id) ? 'sony' : 'xbox'
  root.classList.add('is-couch')
}

function reachable(): HTMLElement[] {
  const all = host.layer().querySelectorAll<HTMLElement>('button, input, select, summary, textarea')
  return [...all].filter(one => {
    if ((one as HTMLButtonElement).disabled || one.closest('.win-controls')) return false
    const [box, style] = [shape(one), getComputedStyle(one)]
    // (A switch's box is never seen, its track is.)
    return box.width > 0 && box.height > 0 && style.visibility !== 'hidden' && (style.opacity !== '0' || one instanceof HTMLInputElement)
  })
}

/** A switch is as large as its row's label, not as its hidden box. */
function shape(one: HTMLElement): DOMRect {
  return ((one instanceof HTMLInputElement && one.type === 'checkbox' && one.closest('label')) || one).getBoundingClientRect()
}

function focus(one: HTMLElement): void {
  one.focus({ preventScroll: true })
  one.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  const canvas = document.getElementById('canvas')
  // (Not at the very edge, so that what comes next is seen.)
  if (canvas?.contains(one)) {
    const [box, room] = [shape(one), canvas.getBoundingClientRect()]
    if (box.bottom > room.bottom - 70) canvas.scrollTop += box.bottom - room.bottom + 70
    if (box.top < room.top + 70) canvas.scrollTop -= room.top + 70 - box.top
  }
  place = shape(one)
}

function focused(): HTMLElement | undefined {
  const now = document.activeElement
  return now instanceof HTMLElement && now !== document.body && host.layer().contains(now) ? now : undefined
}

/** The nearest thing in a direction. Up and down go to the next row, whatever it has, and there to what lies nearest. */
function move(dx: number, dy: number): void {
  const now = focused()
  const all = reachable()
  const from = now ? shape(now) : place
  if (!from) {
    const first = document.querySelector<HTMLElement>('.hero-play:not(:disabled)') ?? all.find(one => document.getElementById('pane')?.contains(one)) ?? all[0]
    if (first) focus(first)
    return
  }
  const middle = (box: DOMRect) => [box.left + box.width / 2, box.top + box.height / 2]
  const [x, y] = middle(from)
  const found: { one: HTMLElement; clear: number; off: number }[] = []
  for (const one of all) {
    if (one === now) continue
    const box = shape(one)
    const [ox, oy] = middle(box)
    const ahead = dx ? (ox - x) * dx : (oy - y) * dy
    const clear = dx ? (dx > 0 ? box.left - from.right : from.left - box.right) : dy > 0 ? box.top - from.bottom : from.top - box.bottom
    if (ahead <= 1 || clear < -4) continue
    // (Left and right stay in the row.)
    if (dx && (box.top > from.bottom || box.bottom < from.top)) continue
    const beside = Math.max(0, box.left - from.right, from.left - box.right)
    found.push({ one, clear, off: dx ? Math.abs(oy - y) : beside * 1000 + Math.abs(ox - x) })
  }
  const next = Math.min(...found.map(({ clear }) => clear))
  const row = found.filter(({ clear }) => clear <= next + (dx ? 2 : 18)).sort((a, b) => a.off - b.off)
  if (row.length) focus(row[0].one)
}

/** Turns a list or a slider, which takes left and right for itself. */
function turn(by: number): boolean {
  const now = focused()
  if (now instanceof HTMLSelectElement) {
    const next = now.selectedIndex + by
    if (now.options[next] && !now.options[next].disabled) {
      now.selectedIndex = next
      now.dispatchEvent(new Event('change', { bubbles: true }))
    }
    return true
  }
  if (now instanceof HTMLInputElement && now.type === 'range') {
    const before = now.value
    if (by > 0) now.stepUp()
    else now.stepDown()
    if (now.value !== before) now.dispatchEvent(new Event('input', { bubbles: true }))
    return true
  }
  return false
}

function press(button: number): void {
  switch (button) {
    case UP: return move(0, -1)
    case DOWN: return move(0, 1)
    case LEFT: return void (turn(-1) || move(-1, 0))
    case RIGHT: return void (turn(1) || move(1, 0))
    case L1: return host.page(-1)
    case R1: return host.page(1)
    case L2: return host.section(-1)
    case R2: return host.section(1)
    case EAST: return host.back()
    case SOUTH: {
      const now = focused()
      if (!now) return move(0, 1)
      place = shape(now)
      if (now instanceof HTMLSelectElement) {
        if (now.selectedIndex < now.options.length - 1) turn(1)
        else {
          now.selectedIndex = 0
          now.dispatchEvent(new Event('change', { bubbles: true }))
        }
      } else now.click()
    }
  }
}

/** Looks once more: with the next picture while something is held, and otherwise often enough for a short press. */
function again(soon: boolean): void {
  if (soon) requestAnimationFrame(look)
  else window.setTimeout(() => look(performance.now()), 40)
}

function look(time: number): void {
  const pads = navigator.getGamepads().filter(pad => pad?.connected && pad.mapping === 'standard') as Gamepad[]
  // (Nobody looks while the game runs or another window is in front: that alone would keep the page awake. `wakeCouch` goes on.)
  if (!pads.length || !couchAllowed() || !document.hasFocus() || host.playing()) {
    running = false
    down.clear()
    return
  }
  if (host.busy()) {
    down.clear()
    again(false)
    return
  }
  const held = new Set<number>()
  let scrolls = false
  for (const pad of pads) {
    pad.buttons.forEach((button, n) => (button.pressed || button.value > 0.5) && held.add(n))
    const [x = 0, y = 0, , scroll = 0] = pad.axes
    if (Math.max(Math.abs(x), Math.abs(y)) > 0.55) held.add(Math.abs(x) > Math.abs(y) ? (x < 0 ? LEFT : RIGHT) : y < 0 ? UP : DOWN)
    if (Math.abs(scroll) > 0.2) {
      scrolls = true
      document.getElementById('canvas')?.scrollBy(0, scroll * 18)
    }
  }
  again(scrolls || held.size > 0)
  for (const button of down.keys()) if (!held.has(button)) down.delete(button)
  if (woken) {
    // What is held since before was meant for the game or the other window, and does nothing here until it is let go.
    woken = false
    for (const button of held) down.set(button, { since: Infinity, last: Infinity })
  }
  for (const button of held) {
    const was = down.get(button)
    if (!was) {
      down.set(button, { since: time, last: time })
      if (!document.documentElement.classList.contains('is-couch')) enter(pads[0].id)
      press(button)
    } else if (button === MENU) {
      // (Held, so that nobody starts the game by a touch.)
      if (was.last === was.since && time - was.since > HOLD) {
        was.last = time
        host.play()
      }
    } else if (button >= UP && button <= RIGHT && time - was.since > REPEATS_AFTER && time - was.last > REPEATS_EACH) {
      was.last = time
      press(button)
    }
  }
}

function begin(): void {
  if (running || !couchAllowed()) return
  running = true
  requestAnimationFrame(look)
}

/** The launcher is in front again, or the game is over. */
export function wakeCouch(): void {
  if (running) return
  woken = true
  begin()
}

export function startCouch(of: CouchHost): void {
  host = of
  window.addEventListener('gamepadconnected', () => {
    // (A browser says so at the first press, which counts.)
    if (!running) woken = false
    begin()
  })
  window.addEventListener('focus', wakeCouch)
  window.addEventListener('pointermove', event => (Math.abs(event.movementX) + Math.abs(event.movementY) > 2 ? leave() : undefined), { passive: true })
  window.addEventListener('pointerdown', leave, { passive: true })
}

/** What the buttons do, for the foot of the page. */
export function couchHints(): string {
  const both = (sony: string, xbox: string) => `<kbd class="pad-sony">${sony}</kbd><kbd class="pad-xbox">${xbox}</kbd>`
  return `
    <p class="couch-hints" aria-hidden="true">
      <span>${both('✕', 'A')}Select</span><span>${both('○', 'B')}Back</span><span>${both('L1 R1', 'LB RB')}Pages</span>
      <span>${both('L2 R2', 'LT RT')}Tabs</span><span>${both('Options', 'Menu')}Hold to play</span>
    </p>`
}
