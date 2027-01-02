// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
/* Setups of the player's: all that the picture depends on, under a name, and as a short text to share. */
import { onlyConsole } from './controls'
import type { Setup, Values } from './types'

const MARK = 'NEAT1.'

/** What belongs to somebody's screen or taste rather than to a setup, and stays out of a code. */
export const OWN = [
  'resolution',
  'display',
  'display_mode',
  'vsync',
  'allowTearing',
  'gamma',
  'hdr',
  'hdrAuto',
  'hdr_peak_nits',
  'hdr_game_nits',
  'hdr_paper_white',
  'perfOverlay',
  'perfOverlaySize',
  'panel_scale',
  'panel_side',
  'trophyNotice',
  'trophySound',
]

async function through(bytes: Uint8Array<ArrayBuffer>, by: CompressionStream | DecompressionStream): Promise<Uint8Array<ArrayBuffer>> {
  const stream = new Blob([bytes]).stream().pipeThrough(by)
  return new Uint8Array(await new Response(stream).arrayBuffer())
}

export async function toCode(setup: Setup): Promise<string> {
  const shared = <T>(all: Record<string, T>) => Object.fromEntries(Object.entries(all).filter(([key]) => !OWN.includes(key)))
  const text = JSON.stringify({ n: setup.name, l: shared(setup.launch), s: shared(setup.settings) })
  const bytes = await through(new TextEncoder().encode(text), new CompressionStream('deflate-raw'))
  return MARK + btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}

/** What a code says, looked through by `fits`: only what this launcher knows and offers. */
export async function fromCode(
  code: string,
  fits: { launch(key: string, value: unknown): boolean; setting(key: string, value: string): boolean },
): Promise<{ setup: Setup; left: number }> {
  const text = code.replace(/\s+/g, '')
  if (!text.startsWith(MARK)) throw new Error('That is no NEAT code. It begins with NEAT1.')
  let said: { n?: unknown; l?: Record<string, unknown>; s?: Record<string, unknown> }
  try {
    const bytes = Uint8Array.from(atob(text.slice(MARK.length).replace(/-/g, '+').replace(/_/g, '/')), c => c.charCodeAt(0))
    said = JSON.parse(new TextDecoder().decode(await through(bytes, new DecompressionStream('deflate-raw'))))
  } catch {
    throw new Error('The code is not whole. Copy all of it, from NEAT1 to its end.')
  }
  const setup: Setup = { name: '', launch: {}, settings: {} }
  if (typeof said.n === 'string') setup.name = said.n.trim().slice(0, 40)
  let left = 0
  for (const [key, value] of Object.entries(said.l ?? {})) {
    // Codes from when there was a console to choose name it. There is one now.
    if (key === onlyConsole.key) continue
    if (!OWN.includes(key) && fits.launch(key, value)) setup.launch[key] = value as string | number | boolean | null
    else left++
  }
  const settings: Values = {}
  for (const [key, value] of Object.entries(said.s ?? {})) {
    if (typeof value === 'string' && !OWN.includes(key) && fits.setting(key, value)) settings[key] = value
    else left++
  }
  setup.settings = settings
  return { setup, left }
}
