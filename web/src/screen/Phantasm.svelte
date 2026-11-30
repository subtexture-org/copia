<script lang="ts">
  // Phantasm: pictures this soul has already made, nearest to what is being
  // said in its conversation now, each fading into the next. Nothing here is
  // user-steerable, per goodlux. The server reads the newest turns from ravel
  // and asks Pan for the nearest pictures; this panel polls it every few seconds.
  import { untrack } from 'svelte'
  import { getPhantasm, type Recall } from './api'
  import { mediaUrl } from '../gallery/api'

  let { soul, name, info = false, onshow }: { soul: string; name: string; info?: boolean; onshow?: (id: string | null) => void } = $props()

  /** How long one picture stays before the next fades in, in milliseconds. */
  const STAY = 9000

  let recall = $state<Recall | null>(null)
  let error = $state<string | null>(null)
  /** Which of the recall's pictures is up. */
  let at = $state(0)
  /** The picture on show, and the one before it, still there underneath
   *  while the new one fades in over it. */
  let over = $state<string | null>(null)
  let under = $state<string | null>(null)
  /** The new picture has arrived from the network and may fade in. */
  let arrived = $state(false)

  function put(id: string | null) {
    if (id === over) return
    under = over
    over = id
    arrived = false
    onshow?.(id)
  }

  async function pull() {
    try {
      const got = await getPhantasm(soul)
      error = null
      // The same answer again: leave the screen alone.
      if (recall && got.asked === recall.asked) return
      recall = got
      at = 0
      put(got.hits[0]?.id ?? null)
    } catch (e) {
      error = String((e as Error).message ?? e)
    }
  }

  function drift() {
    const hits = recall?.hits ?? []
    if (hits.length < 2) return
    at = (at + 1) % hits.length
    put(hits[at].id)
  }

  $effect(() => {
    void soul
    untrack(() => {
      recall = null
      over = null
      under = null
      pull()
    })
    const t = setInterval(pull, 4000)
    const d = setInterval(drift, STAY)
    return () => { clearInterval(t); clearInterval(d) }
  })

  const who = (role: string) => (role === 'assistant' ? name : 'you')
</script>

<div class="phantasm">
  {#if under}
    {#key under}<img class="under" src={mediaUrl(soul, under)} alt="" draggable="false" />{/key}
  {/if}
  {#if over}
    {#key over}
      <img class="over" class:arrived src={mediaUrl(soul, over)} alt="" draggable="false" onload={() => (arrived = true)} />
    {/key}
  {/if}
  {#if error}
    <p class="note err">Could not choose pictures: {error}</p>
  {:else if !recall}
    <p class="note">reading the conversation and asking Pan for pictures…</p>
  {:else if !recall.said.length}
    <p class="note">Nothing has been said in this soul's conversation yet.</p>
  {:else if !recall.hits.length}
    <p class="note">This soul's Pan store holds no pictures to choose from.</p>
  {:else}
    <!-- What is on show and how it was chosen: the words used, the model,
         how many pictures were compared, and how near this one came. -->
    <div class="bar">
      <span class="rank">nearest picture <b>{at + 1}</b> of {recall.hits.length} · closeness <b>{recall.hits[at].score.toFixed(3)}</b> <span class="dim">(1 would be identical)</span></span>
    </div>
    <div class="how">
      {#each recall.said as s (s.at)}
        <p class="said" class:person={s.role !== 'assistant'}><span class="who">{who(s.role)}</span> {s.text}</p>
      {/each}
    </div>
  {/if}
  {#if info}
    <!-- What this panel does, shown only via the title bar's "info" button
         so it does not cover the picture. -->
    <div class="info">
      <h3>How these pictures are chosen</h3>
      <ol>
        <li>CoPIA reads the newest {recall?.turns ?? 4} things said in {name}'s conversation from Ravel, and takes the first {recall?.per_turn ?? 500} characters of each. Tool answers and messages from other souls are left out. These are the lines shown at the bottom of the picture.</li>
        <li>Pan turns those words, all together, into one vector with the model <b>{recall?.index ?? 'qwen3-vl-embedding-2b'}</b>.</li>
        <li>Pan returns the pictures whose own vectors are nearest{#if recall?.among != null}, out of <b>{recall.among.toLocaleString()}</b> in this store{/if}. A picture's vector is a multimedia one: it is made from the picture together with its captions and the prompt it was rendered from.</li>
<li>Pan looks in the graph first and sets aside every picture marked rejected. The {recall?.hits.length ?? 9} nearest of the rest are shown, nearest first, {STAY / 1000} seconds each.</li>
        <li>When the words change, a new set of pictures takes over. Ravel is read every 4 seconds; Pan is asked only when the words have changed.</li>
      </ol>
      <p>"Closeness" is the similarity between the words' vector and the picture's: 1 would be identical, 0 unrelated.</p>
    </div>
  {/if}
</div>

<style>
  .phantasm { position: absolute; inset: 0; background: #000; overflow: hidden; }
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
  .over { opacity: 0; transition: opacity 3s ease; background: #000; }
  .over.arrived { opacity: 1; }
  .note { position: absolute; left: 0; right: 0; top: 0; margin: 0; padding: 0.6rem 0.9rem; color: var(--ink-faint); font-size: 0.85rem; }
  .err { color: var(--warn); white-space: pre-wrap; }
  .bar { position: absolute; left: 0; right: 0; top: 0; display: flex; flex-wrap: wrap; gap: 0.3rem 0.7rem; align-items: center; padding: 0.4rem 0.7rem 1.1rem; background: linear-gradient(rgba(0, 0, 0, 0.78), transparent); font-size: 0.78rem; color: rgba(255, 255, 255, 0.8); }
  code { font-family: var(--mono); font-size: 0.86rem; color: var(--tint-photo); }
  .rank b { color: var(--tint-caption); font-weight: 600; }
  .dim { color: rgba(255, 255, 255, 0.45); }
  .how { position: absolute; left: 0; right: 0; bottom: 0; padding: 1.6rem 0.8rem 0.55rem; background: linear-gradient(transparent, rgba(0, 0, 0, 0.82) 30%); font-size: 0.74rem; line-height: 1.35; }
  .how p { margin: 0 0 0.2rem; }
  .said { color: var(--tint-caption); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .said.person { color: var(--tint-photo); }
  .who { font-family: var(--mono); font-size: 0.66rem; opacity: 0.7; margin-right: 0.3rem; }
  .info { position: absolute; top: 2.2rem; right: 0.6rem; width: min(26rem, calc(100% - 1.2rem)); max-height: calc(100% - 3rem); overflow: auto; padding: 0.7rem 0.9rem; background: rgba(12, 12, 11, 0.94); border: 1px solid var(--rule-strong); font-size: 0.78rem; line-height: 1.4; color: var(--ink-soft); }
  .info h3 { font-family: var(--display); font-size: 0.92rem; margin: 0 0 0.4rem; color: var(--ink); }
  .info ol { margin: 0 0 0.5rem; padding-left: 1.1rem; }
  .info li { margin-bottom: 0.3rem; }
  .info p { margin: 0; }
  .info b { color: var(--tint-date); font-weight: 600; }
</style>
