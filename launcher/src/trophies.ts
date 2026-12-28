// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
/* The Trophies page: all of the game's, how far the player is with each, and what the game says and plays when one is got.
 * The list and the player's file come from `src-tauri/src/trophies.rs`. */
import { invoke } from '@tauri-apps/api/core'
import './trophies.css'

interface Trophy {
  number: number
  name: string
  about: string
  worth: number
  golden: boolean
  percent: number
  /** Seconds since 1970; null: not got yet, or before anybody counted. */
  at: number | null
}

interface Trophies {
  counted: boolean
  trophies: Trophy[]
}

/** What the page has of the launcher. */
export interface TrophiesHost {
  config(): unknown
  /** This page is the one that is seen. */
  visible(): boolean
  redraw(): void
  esc(value: unknown): string
  /** The row of one of the launcher's options. */
  row(key: string): string
  icons: Record<string, string>
}

const FILTERS = ['all', 'unlocked', 'locked'] as const
type Filter = (typeof FILTERS)[number]

const isGot = (trophy: Trophy): boolean => trophy.percent >= 100
const worthOf = (trophies: Trophy[]): number => trophies.reduce((sum, trophy) => sum + trophy.worth, 0)

export class TrophiesPage {
  private state?: Trophies
  private failed?: string
  private filter: Filter = 'all'
  /** The newest look at the file: what an older one says comes too late. */
  private look = 0

  constructor(private host: TrophiesHost) {}

  render(): string {
    const { esc, icons, row } = this.host
    const all = this.state?.trophies ?? []
    const got = all.filter(isGot)
    const [points, most] = [worthOf(got), worthOf(all)]
    const of = { all, unlocked: got, locked: all.filter(trophy => !isGot(trophy)) }
    // What was got last comes first, then what is nearest to it.
    const shown = [...of[this.filter]].sort((a, b) => b.percent - a.percent || (b.at ?? 0) - (a.at ?? 0) || a.number - b.number)
    const filters = FILTERS.map(filter => `
      <button type="button" class="seg-btn" data-trophy-filter="${filter}" aria-pressed="${filter === this.filter}">
        <span>${filter[0].toUpperCase()}${filter.slice(1)} ${of[filter].length}</span>
      </button>`)
    const callout = this.state && !this.state.counted
      ? `<div class="callout" role="note"><div class="callout-body"><span class="callout-icon">${icons.info}</span><p class="callout-text">
          <strong>Nothing is counted yet.</strong> Load your save and play for a minute: what it has already shows up here then.</p></div></div>`
      : ''
    return `
      <div class="runtimes-stack trophies-page">
        <section class="card trophies-head">
          <span class="trophies-cup">${icons.trophies}</span>
          <div class="trophies-sum">
            <div class="trophies-figures"><strong>${got.length}<small> of ${all.length}</small></strong><span>${points}<small> of ${most} G</small></span></div>
            <div class="trophies-bar" role="progressbar" aria-label="Trophies" aria-valuemin="0" aria-valuemax="${all.length}" aria-valuenow="${got.length}">
              <i style="width:${most ? (points / most) * 100 : 0}%"></i>
            </div>
          </div>
          <div class="segmented" role="group" aria-label="Which trophies">${filters.join('')}</div>
        </section>
        ${callout}
        ${this.failed ? `<div class="empty-state">${esc(this.failed)}</div>` : ''}
        <section class="trophies-grid" aria-label="The game's trophies">${shown.map(trophy => this.renderTrophy(trophy)).join('')}</section>
        ${this.state && !shown.length ? `<div class="empty-state">${this.filter === 'locked' ? 'You have them all.' : 'None yet.'}</div>` : ''}
        <section class="card"><div class="flat-rows">${row('trophyNotice')}${row('trophySound')}</div></section>
      </div>`
  }

  private renderTrophy(trophy: Trophy): string {
    const { esc, icons } = this.host
    const got = isGot(trophy)
    const day = trophy.at && new Date(trophy.at * 1000).toLocaleDateString('en', { day: 'numeric', month: 'long', year: 'numeric' })
    const foot = got
      ? `<p class="trophy-when">${day ? `Unlocked on ${day}` : 'Unlocked'}</p>`
      : trophy.percent > 0
        ? `<div class="trophy-far"><div class="trophies-bar"><i style="width:${trophy.percent}%"></i></div><span>${trophy.percent}%</span></div>`
        : ''
    return `
      <article class="trophy${got ? ' is-got' : ''}${trophy.golden ? ' is-golden' : ''}">
        <span class="trophy-cup" aria-hidden="true">${icons.trophies}</span>
        <div class="trophy-text">
          <h3>${esc(trophy.name)}</h3>
          <p>${esc(trophy.about)}</p>
          ${foot}
        </div>
        <span class="trophy-worth">${trophy.worth}<small> G</small></span>
      </article>`
  }

  /** Reads the file again; where nothing changed, nothing is drawn anew. */
  async refresh(): Promise<void> {
    if (!this.host.visible()) return
    const mine = ++this.look
    let [state, failed]: [Trophies?, string?] = []
    try {
      state = await invoke<Trophies>('list_trophies', { config: this.host.config() })
    } catch (error) {
      failed = String(error)
    }
    if (mine !== this.look || (failed === this.failed && JSON.stringify(state) === JSON.stringify(this.state))) return
    ;[this.state, this.failed] = [state, failed]
    if (this.host.visible()) this.host.redraw()
  }

  /** False where the button is not one of this page's. */
  click(button: HTMLElement): boolean {
    const filter = button.dataset.trophyFilter
    if (!filter) return false
    this.filter = filter as Filter
    this.host.redraw()
    return true
  }
}
