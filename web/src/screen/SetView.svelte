<script lang="ts">
  // One picture set: the chosen picture large, the whole set in a strip under
  // it. Click the strip, or use left/right arrows while this panel is in front.
  // Re-fetched every 5 seconds, so a set still being made grows in place.
  import { untrack } from 'svelte'
  import { getSet } from './api'
  import { mediaUrl, thumbUrl } from '../gallery/api'

  let { soul, set, active = false, info = false, onlook }: { soul: string; set: string; active?: boolean; info?: boolean; onlook?: (id: string | null) => void } = $props()

  let ids = $state<string[]>([])
  let at = $state(0)
  let error = $state<string | null>(null)
  let loaded = $state(false)

  async function pull() {
    try {
      const got = await getSet(soul, set)
      error = null
      const was = ids[at]
      ids = got.ids
      // Stay on the same picture when the set grows around it.
      const i = was ? ids.indexOf(was) : -1
      at = i >= 0 ? i : Math.min(at, Math.max(0, ids.length - 1))
      if (!loaded && ids.length) onlook?.(ids[at])
      loaded = true
    } catch (e) {
      error = String((e as Error).message ?? e)
    }
  }

  function go(i: number) {
    if (!ids.length) return
    at = (i + ids.length) % ids.length
    onlook?.(ids[at])
  }

  function key(e: KeyboardEvent) {
    if (!active || e.metaKey || e.ctrlKey || e.altKey) return
    if (e.key === 'ArrowRight') { e.preventDefault(); go(at + 1) }
    else if (e.key === 'ArrowLeft') { e.preventDefault(); go(at - 1) }
  }

  $effect(() => {
    void soul
    void set
    untrack(() => {
      ids = []
      at = 0
      loaded = false
      pull()
    })
    const t = setInterval(pull, 5000)
    return () => clearInterval(t)
  })
</script>

<svelte:window onkeydown={key} />

<div class="set">
  <div class="big">
    {#if error}
      <p class="note err">Could not read the set {set}: {error}</p>
    {:else if !loaded}
      <p class="note">reading the set {set}…</p>
    {:else if !ids.length}
      <p class="note">Pan holds no pictures in a set named {set}.</p>
    {:else}
      {#key ids[at]}<img src={mediaUrl(soul, ids[at])} alt="" draggable="false" />{/key}
      <div class="bar">
        <span class="where">picture <b>{at + 1}</b> of {ids.length} in the set <b class="name">{set}</b>, oldest first</span>
      </div>
    {/if}
    {#if info}
      <div class="info">
        <h3>A picture set</h3>
        <p>These are the pictures in Pan that belong to the set <b>{set}</b>, oldest first. Pictures marked rejected are left out. Click a picture in the strip, or use the left and right arrow keys. The set is read again every 5 seconds, so new pictures appear as they are made.</p>
      </div>
    {/if}
  </div>
  {#if ids.length > 1}
    <div class="strip">
      {#each ids as id, i (id)}
        <button class:on={i === at} onclick={() => go(i)} title={id}><img src={thumbUrl(soul, id)} alt="" loading="lazy" draggable="false" /></button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .set { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--stage); }
  /* The large picture is laid over its box, never sized by its own pixels,
     so a big picture cannot push the strip out of the panel. */
  .big { position: relative; flex: 1; min-height: 0; overflow: hidden; }
  .big img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; display: block; }
  .note { color: var(--ink-faint); font-size: 0.85rem; padding: 0.8rem; }
  .err { color: var(--warn); white-space: pre-wrap; }
  .bar { position: absolute; left: 0; right: 0; top: 0; display: flex; flex-wrap: wrap; gap: 0.3rem 0.7rem; align-items: center; padding: 0.4rem 0.7rem 1.1rem; background: linear-gradient(rgba(0, 0, 0, 0.78), transparent); font-size: 0.78rem; color: rgba(255, 255, 255, 0.8); }
  code { font-family: var(--mono); font-size: 0.86rem; color: var(--tint-photo); }
  .where b { color: var(--tint-caption); font-weight: 600; }
  .where .name { color: var(--tint-date); }
  .info { position: absolute; top: 2.2rem; right: 0.6rem; width: min(24rem, calc(100% - 1.2rem)); padding: 0.7rem 0.9rem; background: rgba(12, 12, 11, 0.94); border: 1px solid var(--rule-strong); font-size: 0.78rem; line-height: 1.4; color: var(--ink-soft); }
  .info h3 { font-family: var(--display); font-size: 0.92rem; margin: 0 0 0.4rem; color: var(--ink); }
  .info p { margin: 0; }
  .info b { color: var(--tint-date); font-weight: 600; }
  .strip { flex: none; height: 100px; box-sizing: border-box; display: flex; gap: 4px; padding: 6px; overflow-x: auto; border-top: 1px solid var(--rule-strong); background: var(--stage-cell); }
  .strip button { flex: none; width: 84px; height: 84px; padding: 0; border: 2px solid transparent; background: #000; opacity: 0.6; }
  .strip button:hover { opacity: 1; }
  .strip button.on { border-color: var(--tint-photo); opacity: 1; }
  .strip img { width: 100%; height: 100%; object-fit: cover; display: block; }
</style>
