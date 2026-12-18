// Everything the page knows comes from this server's /api, which asks
// Syrinx. Shapes follow Syrinx's own answers (GET :7400/openapi.json).

export type GitLexAsOf = { synced_to: string | null; syncing: boolean; last_error: string | null }
export type RavelAsOf = { last_sync: string | null; last_error: string | null }
export type AsOf = { 'git-lex'?: GitLexAsOf; ravel?: RavelAsOf }
export type Stores = { 'git-lex'?: string; pan?: string; ravel?: string }

export type Squaddie = {
  id: string
  genesis: string | null
  name: string | null
  /** The soul's username, when it has one: what the page address carries. */
  username?: string | null
  /** Syrinx 0.16 lists the engines by name; older ones gave a record. */
  stores: Stores | string[]
  as_of: AsOf
  /** A soul with a key on this machine. null: the list could not be read. */
  bound: boolean | null
}

/** As Syrinx answers /whoami since 0.11.0: the caller is a "squaddie". */
export type Caller = { squaddie: string; actor?: string | null } | null

export type Status = {
  syrinx: { up: boolean; url: string; version?: string | null; error?: string | null }
  caller: { known: true; caller: Caller } | { known: false; error: string }
  /** Who this server took the request to be from, before asking Syrinx. */
  you: { kind: 'person' } | { kind: 'soul'; genesis: string; name: string }
  service: { name: string; no_token_because: string | null }
}

/** A failed lookup is thrown, never returned as an empty value: the page
 *  must be able to tell "nothing there" from "could not find out". */
async function ask<T>(path: string): Promise<T> {
  let r: Response
  try {
    r = await fetch(path)
  } catch (e) {
    throw new Error(`CoPIA's own server did not answer (${path}): ${e}`)
  }
  const body = await r.json().catch(() => null)
  if (!r.ok) throw new Error(body?.error ?? `${path} answered ${r.status}`)
  return body as T
}

export const getStatus = () => ask<Status>('/api/status')
export const getSquad = () => ask<{ squad: Squaddie[]; bound_error: string | null }>('/api/squad')
export const getSquaddie = (id: string) => ask<{ squaddie: Squaddie }>(`/api/squad/${id}`)
