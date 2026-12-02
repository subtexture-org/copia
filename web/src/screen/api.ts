// The list of panels open on one soul's screen, as this server keeps it.
// The soul and the person both read and write it.

export type Kind = 'markdown' | 'mermaid' | 'text' | 'image' | 'video' | 'gallery' | 'phantasm' | 'phantasm2' | 'wordmatch' | 'topology' | 'set'

export interface Panel {
  id: string
  kind: Kind
  title: string
  /** Text for markdown, mermaid and text; a Pan picture id for image. */
  body: string
  x: number
  y: number
  w: number
  h: number
  /** Who opened it. */
  by: 'soul' | 'person'
  at: number
}

export interface Focus {
  media: string | null
  panel: string | null
  seconds: number | null
  by: 'soul' | 'person'
  at: number
}

export interface Screen {
  rev: number
  /** Goes up when what is on screen changes; moving a panel does not count. */
  view: number
  /** The person's switch: may the soul be told what is on this screen. */
  coview: boolean
  focus: Focus | null
  panels: Panel[]
}

/** One line of the tee: what the soul was told, or what its tool looked at. */
export interface Line {
  n: number
  at: number
  way: 'told' | 'looked'
  tool: string
  text: string
  media: string | null
}

async function call<T>(path: string, init?: RequestInit): Promise<T> {
  let r: Response
  try {
    r = await fetch(path, init)
  } catch (e) {
    throw new Error(`CoPIA's own server did not answer: ${e}`)
  }
  const body = await r.json().catch(() => null)
  if (!r.ok) throw new Error(body?.error ?? `${path} answered ${r.status}`)
  return body as T
}

const json = (method: string, data: unknown): RequestInit => ({
  method,
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify(data),
})

const base = (soul: string) => `/api/squad/${soul}/screen`
export const getScreen = (soul: string) => call<Screen>(base(soul))
export const openPanel = (soul: string, kind: Kind, title = '', body = '') => call<Panel>(base(soul), json('POST', { kind, title, body }))
export const placePanel = (soul: string, id: string, at: { x: number; y: number; w: number; h: number }) =>
  call<{ ok: true }>(`${base(soul)}/${id}`, json('PUT', at))
export const closePanel = (soul: string, id: string) => call<{ ok: true }>(`${base(soul)}/${id}`, { method: 'DELETE' })
export const closeAll = (soul: string) => call<{ closed: number }>(base(soul), { method: 'DELETE' })
export const setFocus = (soul: string, f: { media?: string | null; panel?: string | null; seconds?: number | null }) =>
  call<{ focus: Focus | null }>(`${base(soul)}/focus`, json('PUT', f))
export const setCoview = (soul: string, on: boolean) => call<{ coview: boolean }>(`${base(soul)}/coview`, json('PUT', { on }))
export const getTee = (soul: string, after = 0) => call<{ lines: Line[] }>(`/api/squad/${soul}/tee?after=${after}`)

/** One thing said in the soul's conversation. */
export interface Said {
  role: string
  at: string
  text: string
}
/** Pictures the soul has made, nearest to what is being said now. */
export interface Recall {
  said: Said[]
  hits: { id: string; score: number }[]
  asked: number
  /** The Pan search index used, and how many pictures it holds. */
  index: string
  among: number | null
  turns: number
  per_turn: number
  /** The exact text Pan was searched with, and how long Pan took. */
  words: string
  took_ms: number
  /** How many pictures Pan was asked for, and the graph pattern it ran first. */
  asked_for: number
  gate: string
}
export const getPhantasm = (soul: string) => call<Recall>(`/api/squad/${soul}/phantasm`)

/** One turn in the soul's ravel graph. `kind` is the server's reading. */
export interface Turn {
  id: string
  at: string
  role: string
  kind: 'soul' | 'tool call' | 'person' | 'tool output' | 'another soul' | 'harness note'
  /** For a turn from another soul: the name it gave. */
  from: string | null
  text: string
  length: number
}
export const getTurns = (soul: string) => call<{ turns: Turn[]; took_ms: number }>(`/api/squad/${soul}/turns`)

/** Past turns holding words from the person's newest message. */
export interface Found {
  message: string
  message_at: string
  words: string[]
  before: string
  recent_hours: number
  matches: { id: string; at: string; role: string; words: string[]; near: string; length: number }[]
  asked: number
  took_ms: number
  query: string
}
/** Null when the person has said nothing among the newest 500 turns. */
export const getWordMatch = (soul: string) => call<Found | null>(`/api/squad/${soul}/wordmatch`)

/** The pictures of one picture set, oldest first. */
export const getSet = (soul: string, set: string) => call<{ set: string; ids: string[] }>(`/api/squad/${soul}/set/${encodeURIComponent(set)}`)

/** One turn's label and numbers from ravel's `spectral-spo` extractor. */
export interface Measured {
  label: string
  delta_s: number
  f_open: number
  delta_h: number
  bridges: number
  retractions: number
  max_span: number
  fiedler: number
}
/** A relation between two mentions in one turn. Offsets are code points. */
export interface Relation {
  subj: string
  pred: string
  obj: string
  polarity: 'assert' | 'retract' | 'question'
  channel: 'bridge' | 'open' | 'local' | 'retract'
  span: number
  head: [number, number]
  tail: [number, number]
  withdraws: { turn: string; subj: string; pred: string; obj: string } | null
}
export interface TopologyTurn {
  id: string
  role: string
  speaker: 'assistant' | 'human' | 'peer'
  author: string
  at: string
  text: string
  /** Null if ravel sent the turn without numbers. */
  measured: Measured | null
  mentions: { start: number; end: number; entity: string; kind: string }[]
  relations: Relation[]
}
export interface Topology {
  /** Null when ravel has not measured the soul's newest conversation. */
  status: { reader: string; version: string; backend: string; computed_at: string; through_event_id: string; turns: number } | null
  /** The id of the soul's newest conversation. */
  conversation: string
  /** False while CoPIA is not asking ravel for relations. */
  relations_read: boolean
  /** Measured turns only: fewer than the transcript's. */
  turns: TopologyTurn[]
}
/** Null when ravel has not measured again since `have` (a `computed_at`). */
export const getTopology = (soul: string, have?: string) =>
  call<Topology | null>(`/api/squad/${soul}/topology${have ? `?have=${encodeURIComponent(have)}` : ''}`)
