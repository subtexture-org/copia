<script lang="ts">
  // Phantasm 2: Phantasm's search, laid out to be checked rather than watched:
  // the exact text Pan was searched with, when it ran, and the nine nearest
  // pictures in order. Nothing fades; the grid changes only when a new search
  // has run, and says so.
  import { untrack } from 'svelte'
  import { getPhantasm, type Recall } from './api'
  import { thumbUrl } from '../gallery/api'

  let { soul, name, onlook }: { soul: string; name: string; onlook?: (id: string | null) => void } = $props()

  /** How many pictures are shown: a three by three grid. */
  const SHOWN = 9

  let recall = $state<Recall | null>(null)
  let error = $state<string | null>(null)
  /** The ids of the search before this one, to mark which pictures are new. */
  let before = $state<string[] | null>(null)
  /** How many searches this panel has seen since it opened, and when each
   *  of the last few ran. */
  let count = $state(0)
  let past = $state<{ asked: number; fresh: number }[]>([])
  /** When the server was last asked, and the clock now, in milliseconds. */
  let checked = $state<number | null>(null)
  let now = $state(Date.now())
  let picked = $state<string | null>(null)
  /** A request to the server has been open over half a second: Ravel alone
   *  answers in hundredths, so this means Pan is being searched. */
  let searching = $state(false)

  async function pull() {
    const slow = setTimeout(() => (searching = true), 500)
    try {
      const got = await getPhantasm(soul)
      error = null
      checked = Date.now()
      if (recall && got.asked === recall.asked) return
      const old = recall ? recall.hits.slice(0, SHOWN).map((h) => h.id) : null
      const fresh = old ? got.hits.slice(0, SHOWN).filter((h) => !old.includes(h.id)).length : got.hits.slice(0, SHOWN).length
      before = old
      recall = got
      count += 1
      past = [{ asked: got.asked, fresh }, ...past].slice(0, 6)
    } catch (e) {
      error = String((e as Error).message ?? e)
    } finally {
      clearTimeout(slow)
      searching = false
    }
  }

  $effect(() => {
    void soul
    untrack(() => {
      recall = null
      before = null
      count = 0
      past = []
      pull()
    })
    const t = setInterval(pull, 4000)
    const c = setInterval(() => (now = Date.now()), 1000)
    return () => { clearInterval(t); clearInterval(c) }
  })

  const who = (role: string) => (role === 'assistant' ? name : 'you')
  const clock = (s: number) => new Date(s * 1000).toLocaleTimeString()
  const ago = (ms: number) => {
    const s = Math.max(0, Math.round((now - ms) / 1000))
    return s < 90 ? `${s} s ago` : `${Math.round(s / 60)} min ago`
  }
  const shown = $derived(recall?.hits.slice(0, SHOWN) ?? [])
  const isNew = (id: string) => before !== null && !before.includes(id)

  function pick(id: string) {
    picked = id
    onlook?.(id)
  }
</script>

<div class="p2">
  {#if error}
    <p class="err">The search could not be run: {error}</p>
  {/if}
  {#if !recall}
    {#if !error}<p class="wait">reading the conversation from Ravel and searching Pan…</p>{/if}
  {:else}
    <section class="when">
      <p class="state" class:busy={searching} class:fresh={!searching && now - recall.asked * 1000 < 15000}>
        {#if searching}
          SEARCHING PAN NOW
        {:else if now - recall.asked * 1000 < 15000}
          NEW RESULTS · {ago(recall.asked * 1000)}
        {:else}
          waiting for a new message · these results are from {ago(recall.asked * 1000)}
        {/if}
      </p>
      {#key recall.asked}
        <p class="line flash">
          <b>Search {count}</b> since this panel opened ·
          Pan was searched at <b>{clock(recall.asked)}</b> ({ago(recall.asked * 1000)}) ·
          Pan answered in <b>{(recall.took_ms / 1000).toFixed(2)} s</b>
        </p>
      {/key}
      <p class="line dim">
        What starts a search: every 4 seconds CoPIA reads the newest {recall.turns} messages from Ravel. If they differ from last time, Pan is searched once with them. Nothing else starts one. Ravel was last read {checked ? ago(checked) : 'never'} and the messages were the same. A message reaches Ravel up to a minute or two after it is said.
      </p>
      {#if past.length > 1}
        <p class="line dim">
          Earlier searches:
          {#each past.slice(1) as h, i (h.asked)}{i ? ', ' : ' '}{clock(h.asked)} ({h.fresh} new){/each}
        </p>
      {/if}
    </section>

    <div class="body">
      <section class="text">
        <h3>The exact text Pan was searched with</h3>
        <p class="dim">
          The newest {recall.turns} messages in {name}'s conversation (yours or {name}'s, whichever came last), first {recall.per_turn} characters of each, joined into one text ({recall.words.length.toLocaleString()} characters), in the order shown: older first, newest last.
        </p>
        {#each recall.said as s (s.at)}
          <div class="turn" class:person={s.role !== 'assistant'}>
            <p class="head">{who(s.role)} · {new Date(s.at).toLocaleTimeString()}</p>
            <pre>{s.text}</pre>
          </div>
        {/each}
        {#if !recall.said.length}
          <p class="dim">Nothing has been said in this conversation yet, so nothing was searched.</p>
        {/if}
        <h3>Where it was searched</h3>
        <p class="dim">
          Pan's index <b>{recall.index}</b>{#if recall.among != null}, which holds <b>{recall.among.toLocaleString()}</b> of {name}'s pictures{/if}.
        </p>
<h3>How Pan searched: graph first, then nearness</h3>
        <p class="dim">
          1. Pan ran this graph pattern over {name}'s pictures to decide which ones may be answers. It leaves out every picture marked rejected:
        </p>
        <pre>{recall.gate}</pre>
        <p class="dim">
          2. Among the pictures that passed, Pan returned the <b>{recall.asked_for}</b> nearest to the text. All {shown.length} are shown.
        </p>
      </section>

      <section class="grid">
        <h3>
          The {shown.length} nearest pictures, nearest first
          {#if before !== null}<span class="dim"> · {shown.filter((h) => isNew(h.id)).length} new since the search before</span>{/if}
        </h3>
        {#key recall.asked}
          <div class="cells flash">
            {#each shown as h, i (h.id)}
              <button class="cell" class:picked={picked === h.id} onclick={() => pick(h.id)} title="put this picture's id in the title bar">
                <img src={thumbUrl(soul, h.id)} alt="" loading="lazy" draggable="false" />
                <span class="tag"><b>{i + 1}</b> · {h.score.toFixed(3)}{#if isNew(h.id)} · <i>new</i>{/if}</span>
                <span class="id">{h.id}</span>
              </button>
            {/each}
          </div>
        {/key}
        {#if !shown.length && recall.said.length}
          <p class="dim">Pan returned no pictures for this text.</p>
        {/if}
        <p class="dim">The number after each rank is closeness: 1 would be identical to the text, 0 unrelated.</p>
      </section>
    </div>
  {/if}
</div>

<style>
  .p2 { position: absolute; inset: 0; overflow: auto; padding: 0.6rem 0.8rem; font-size: 0.8rem; line-height: 1.4; color: var(--ink-soft); background: var(--paper); }
  h3 { font-family: var(--display); font-size: 0.86rem; margin: 0.6rem 0 0.3rem; color: var(--ink); font-weight: 600; }
  h3:first-child { margin-top: 0; }
  p { margin: 0 0 0.3rem; }
  b { color: var(--ink); font-weight: 600; }
  .dim { color: var(--ink-faint); }
  .dim b { color: var(--ink-soft); }
  .err { color: var(--warn); white-space: pre-wrap; }
  .when { border-bottom: 1px solid var(--rule); padding-bottom: 0.4rem; margin-bottom: 0.5rem; }
  .line { margin: 0 0 0.15rem; }
  .state { display: inline-block; margin: 0 0 0.35rem; padding: 0.15rem 0.5rem; border: 1px solid var(--rule-strong); font-family: var(--mono); font-size: 0.74rem; color: var(--ink-faint); }
  .state.busy { background: #ffd76a; color: #000; border-color: #ffd76a; font-weight: 700; animation: blink 0.7s steps(2) infinite; }
  .state.fresh { background: var(--tint-date); color: #000; border-color: var(--tint-date); font-weight: 700; }
  @keyframes blink { 50% { opacity: 0.45; } }
  .body { display: grid; grid-template-columns: minmax(14rem, 1fr) minmax(0, 2fr); gap: 0.9rem; }
  .turn { border-left: 3px solid var(--tint-caption); padding-left: 0.5rem; margin-bottom: 0.45rem; }
  .turn.person { border-left-color: var(--tint-photo); }
  .head { font-family: var(--mono); font-size: 0.68rem; color: var(--ink-faint); margin: 0; }
  pre { margin: 0; white-space: pre-wrap; word-break: break-word; font-family: var(--mono); font-size: 0.7rem; line-height: 1.35; color: var(--ink-soft); }
  .cells { display: grid; grid-template-columns: repeat(3, 1fr); gap: 0.4rem; }
  .cell { position: relative; padding: 0; border: 1px solid var(--rule); background: #000; cursor: pointer; aspect-ratio: 1; overflow: hidden; }
  .cell.picked { outline: 2px solid var(--tint-date); }
  .cell img { width: 100%; height: 100%; object-fit: contain; display: block; }
  .tag, .id { position: absolute; left: 0; padding: 0.1rem 0.35rem; background: rgba(0, 0, 0, 0.72); color: #fff; font-family: var(--mono); font-size: 0.68rem; }
  .tag { top: 0; }
  .tag b { color: #fff; }
  .tag i { color: #ffd76a; font-style: normal; }
  .id { bottom: 0; }
  /* One short flash when a new search has replaced the last one. */
  .flash { animation: flash 1.6s ease-out; }
  @keyframes flash { from { background: color-mix(in oklab, var(--tint-date), transparent 55%); } to { background: transparent; } }
</style>
