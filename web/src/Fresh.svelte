<script lang="ts">
  // Freshness of each of a squaddie's stores, as Syrinx reports it (`as_of`).
  // Four states must look distinct: up to date, reported fault, no such store,
  // and reading failed (dashed, "?"). git-lex and ravel are synced copies;
  // Pan's store is the original, so it shows no "as of" and says so.
  import type { Squaddie } from './api'

  let { squaddie, failed = null }: { squaddie: Squaddie | null; failed?: string | null } = $props()

  let now = $state(Date.now())
  $effect(() => {
    const t = setInterval(() => (now = Date.now()), 15_000)
    return () => clearInterval(t)
  })

  function ago(iso: string): string {
    const ms = now - new Date(iso).getTime()
    if (!Number.isFinite(ms)) return iso
    const s = Math.max(0, Math.round(ms / 1000))
    if (s < 90) return `${s} s ago`
    const m = Math.round(s / 60)
    if (m < 90) return `${m} min ago`
    const h = Math.round(m / 60)
    if (h < 48) return `${h} h ago`
    return `${Math.round(h / 24)} days ago`
  }

  type Cell = { engine: string; kind: 'ok' | 'busy' | 'fault' | 'none' | 'unknown' | 'original'; text: string; title: string }

  const cells = $derived.by((): Cell[] => {
    const engines = ['git-lex', 'pan', 'ravel'] as const
    if (!squaddie) {
      return engines.map((e) => ({ engine: e, kind: 'unknown', text: '?', title: failed ?? 'not read yet' }))
    }
    return engines.map((e): Cell => {
      if (!(Array.isArray(squaddie.stores) ? squaddie.stores.includes(e) : squaddie.stores?.[e])) return { engine: e, kind: 'none', text: 'no store', title: `this squaddie has no ${e} store` }
      if (e === 'pan') return { engine: e, kind: 'original', text: 'original', title: "Pan's store is the original, not a copy, so it has no sync time" }
      if (e === 'git-lex') {
        const a = squaddie.as_of['git-lex']
        if (!a) return { engine: e, kind: 'unknown', text: '?', title: 'Syrinx gave no freshness for this store' }
        if (a.last_error) return { engine: e, kind: 'fault', text: 'sync fault', title: a.last_error }
        if (a.syncing) return { engine: e, kind: 'busy', text: 'syncing', title: `last complete at commit ${a.synced_to ?? 'none'}` }
        if (!a.synced_to) return { engine: e, kind: 'unknown', text: '?', title: 'no commit synced yet' }
        return { engine: e, kind: 'ok', text: `at ${a.synced_to.slice(0, 7)}`, title: `the graph holds the repo as of commit ${a.synced_to}` }
      }
      const a = squaddie.as_of.ravel
      if (!a) return { engine: e, kind: 'unknown', text: '?', title: 'Syrinx gave no freshness for this store' }
      if (a.last_error) return { engine: e, kind: 'fault', text: 'sync fault', title: a.last_error }
      if (!a.last_sync) return { engine: e, kind: 'unknown', text: '?', title: 'never synced' }
      return { engine: e, kind: 'ok', text: ago(a.last_sync), title: `conversations read up to ${a.last_sync}` }
    })
  })
</script>

<div class="fresh">
  {#each cells as c (c.engine)}
    <span class="cell {c.kind}" title={c.title}><b>{c.engine}</b> {c.text}</span>
  {/each}
</div>

<style>
  .fresh { display: flex; gap: 0.5rem; flex-wrap: wrap; }
  .cell { border: 1px solid var(--rule-strong); padding: 0.05rem 0.5rem; font-size: 0.85rem; color: var(--ink-soft); white-space: nowrap; }
  .cell b { font-weight: 400; color: var(--ink-faint); margin-right: 0.3rem; }
  .cell.ok { border-color: var(--live); color: var(--ink); }
  .cell.busy { border-color: var(--warn); color: var(--warn); }
  .cell.fault { border-color: var(--dead); color: var(--dead); }
  .cell.none { border-color: var(--rule); color: var(--ink-faint); }
  .cell.original { border-color: var(--rule-strong); }
  .cell.unknown { border-style: dashed; border-color: var(--ink-faint); color: var(--ink-faint); }
</style>
