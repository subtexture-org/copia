// What the gallery asks this server for. A picture is always named together
// with the squaddie whose store it is in: the server checks that the caller may
// see that squaddie before it fetches anything.

/** Columns, newest first. Index i is one picture across all four. */
export interface Images {
  squaddie: string
  /** When Syrinx was asked, Unix seconds. */
  built: number
  ids: string[]
  /** Unix seconds of when each picture was asked for (pan:renderRequestDate). */
  t: number[]
  rating: number[]
  /** 1 picked, 0 neither, -1 rejected. */
  flag: number[]
  /** Pictures whose date could not be read, left out of the list. */
  undated: number
}

/** A failed lookup is thrown, never returned as an empty list. */
export async function getImages(squaddie: string, fresh = false): Promise<Images> {
  const path = `/api/squad/${squaddie}/images${fresh ? '?fresh=1' : ''}`
  let r: Response
  try {
    r = await fetch(path)
  } catch (e) {
    throw new Error(`CoPIA's own server did not answer (${path}): ${e}`)
  }
  const body = await r.json().catch(() => null)
  if (!r.ok || !body || !Array.isArray(body.ids)) throw new Error(body?.error ?? `${path} answered ${r.status}`)
  return { squaddie, ...body }
}

export const thumbUrl = (squaddie: string, id: string) => `/api/squad/${squaddie}/thumb/${id}`
export const mediaUrl = (squaddie: string, id: string) => `/api/squad/${squaddie}/media/${id}`
