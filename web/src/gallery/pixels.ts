// Copied from subtexture-ui 75cafda (web/src/sections/pan/pixels.ts, w3bl0rd); pool keyed by squaddie and id.
// A small pool of decoded full-size <img> elements around the current image,
// so moving to the next one never waits on network or decode. A 1536x1536
// image decodes to about 9 MB, so the pool stays small and evicts oldest first.

import { mediaUrl } from './api'

interface Entry {
  img: HTMLImageElement
  ready: Promise<HTMLImageElement>
  done: boolean
  failed: boolean
  used: number
}

const LIMIT = 14
const pool = new Map<string, Entry>()
let clock = 0

export function get(squaddie: string, id: string): Entry {
  const key = `${squaddie}/${id}`
  let e = pool.get(key)
  if (!e) {
    const img = new Image()
    img.decoding = 'async'
    img.draggable = false
    img.src = mediaUrl(squaddie, id)
    const entry: Entry = {
      img,
      done: false,
      failed: false,
      used: ++clock,
      ready: img.decode().then(
        () => {
          entry.done = true
          return img
        },
        (err) => {
          entry.failed = true
          pool.delete(key)
          throw err
        },
      ),
    }
    entry.ready.catch(() => {})
    e = entry
    pool.set(key, e)
    trim()
  }
  e.used = ++clock
  return e
}

/** Decoded and ready to show without a wait. */
export function ready(squaddie: string, id: string): HTMLImageElement | null {
  const e = pool.get(`${squaddie}/${id}`)
  if (!e || !e.done) return null
  e.used = ++clock
  return e.img
}

/** Warm the pool around a position: mostly ahead in the direction of travel. */
export function around(squaddie: string, ids: string[], i: number, dir: number) {
  const order = dir >= 0 ? [0, 1, 2, 3, -1, 4, -2] : [0, -1, -2, -3, 1, -4, 2]
  for (const d of order) {
    const k = i + d
    if (k >= 0 && k < ids.length) get(squaddie, ids[k])
  }
}

function trim() {
  if (pool.size <= LIMIT) return
  const old = [...pool.entries()].sort((a, b) => a[1].used - b[1].used)
  for (const [id, e] of old.slice(0, pool.size - LIMIT)) {
    // An element on screen is the one in use; never take it away.
    if (e.img.isConnected) continue
    e.img.src = ''
    pool.delete(id)
  }
}
