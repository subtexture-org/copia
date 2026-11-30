<script lang="ts">
  // One squaddie's pictures: a grid, and one picture large. Read-only: stars
  // and flags show as Pan holds them; writes are not designed yet.
  // Keys: arrows move, Enter or double click opens, Escape or double click
  // closes, R reloads the list from Syrinx.
  import { getImages, type Images } from './api'
  import Grid from './Grid.svelte'
  import Loupe from './Loupe.svelte'

  interface Props {
    squaddie: string
    /** Keys are taken only by the panel in front. */
    active?: boolean
    /** Told which picture is open large, or null when none is. */
    onlook?: (id: string | null) => void
  }
  let { squaddie, active = true, onlook }: Props = $props()

  let images = $state<Images | null>(null)
  let error = $state<string | null>(null)
  let loading = $state(false)
  let cursor = $state(0)
  let dir = $state(1)
  let large = $state(false)
  let cols = $state(1)
  let size = $state(180)

  async function load(id: string, fresh = false) {
    loading = true
    try {
      const got = await getImages(id, fresh)
      if (id !== squaddie) return
      images = got
      error = null
      if (cursor >= got.ids.length) cursor = Math.max(0, got.ids.length - 1)
    } catch (e) {
      if (id !== squaddie) return
      // The old list is taken down, not left up as if it were current.
      images = null
      error = String((e as Error).message ?? e)
    } finally {
      if (id === squaddie) loading = false
    }
  }

  $effect(() => {
    const id = squaddie
    images = null
    error = null
    cursor = 0
    large = false
    load(id)
  })

  // Say which picture is open large, once the person has settled on it:
  // stepping quickly through twenty pictures reports the last one only.
  $effect(() => {
    const id = large && images ? (images.ids[cursor] ?? null) : null
    const t = setTimeout(() => onlook?.(id), id ? 600 : 0)
    return () => clearTimeout(t)
  })

  function move(by: number) {
    if (!images || !images.ids.length) return
    dir = by >= 0 ? 1 : -1
    cursor = Math.min(images.ids.length - 1, Math.max(0, cursor + by))
  }

  function onkey(e: KeyboardEvent) {
    if (!active) return
    if (e.metaKey || e.ctrlKey || e.altKey) return
    const t = e.target as HTMLElement | null
    if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA')) return
    const step = large ? 1 : cols
    switch (e.key) {
      case 'ArrowRight': move(1); break
      case 'ArrowLeft': move(-1); break
      case 'ArrowDown': move(step); break
      case 'ArrowUp': move(-step); break
      case 'Enter': if (images?.ids.length) large = !large; break
      case 'Escape': large = false; break
      case 'r': case 'R': load(squaddie, true); break
      default: return
    }
    e.preventDefault()
  }

  const when = (t: number) => new Date(t * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
</script>

<svelte:window onkeydown={onkey} />

<div class="gallery">
  <div class="bar">
    {#if error}
      <span class="err">Could not list this squaddie's pictures: {error}</span>
    {:else if !images}
      <span class="dim">asking Syrinx for the pictures…</span>
    {:else if !images.ids.length}
      <span class="dim">This squaddie's Pan store holds no pictures.</span>
    {:else}
      <span>{(cursor + 1).toLocaleString()} of {images.ids.length.toLocaleString()}</span>
      <span class="dim">{images.ids[cursor]}</span>
      <span class="dim">asked for {when(images.t[cursor])}</span>
      {#if images.undated}<span class="warn">{images.undated.toLocaleString()} left out: no readable date</span>{/if}
    {/if}
    <span class="grow"></span>
    {#if images && !large}
      <input type="range" min="90" max="420" step="10" bind:value={size} title="thumbnail size" />
    {/if}
    {#if images}
      <span class="dim" title="when Syrinx was asked for this list">list from {when(images.built)}</span>
    {/if}
    <button onclick={() => load(squaddie, true)} disabled={loading}>{loading ? 'asking…' : 'ask again'}</button>
  </div>
  <div class="stage">
    {#if images && images.ids.length}
      {#if large}
        <Loupe {images} {cursor} {dir} onclose={() => (large = false)} />
      {:else}
        <Grid {images} {cursor} {size} bind:cols onpick={(i) => (cursor = i)} onopen={(i) => { cursor = i; large = true }} />
      {/if}
    {/if}
  </div>
</div>

<style>
  .gallery { position: absolute; inset: 0; display: flex; flex-direction: column; }
  .bar { display: flex; gap: 0.9rem; align-items: center; padding: 0.3rem 0.9rem; font-size: 0.85rem; border-bottom: 1px solid var(--rule-strong); }
  .grow { flex: 1; }
  .stage { position: relative; flex: 1; min-height: 0; background: var(--stage); }
  .dim { color: var(--ink-faint); }
  .err, .warn { color: var(--warn); white-space: pre-wrap; }
  button { font-size: 0.8rem; }
</style>
