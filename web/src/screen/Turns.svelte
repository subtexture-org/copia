<script lang="ts">
  // The newest turns in this soul's ravel graph: the server fetches the newest
  // 40, this column polls every 3 seconds and appends what is new. Colour marks
  // the kind of turn; ravel stores only "user"/"assistant", so person, tool or
  // other soul is this server's reading. Pan ids, paths and URLs are coloured.
  import { tick, untrack } from 'svelte'
  import { getTurns, type Turn } from './api'

  let { soul, name }: { soul: string; name: string } = $props()

  /** Most turns kept on the page. */
  const KEPT = 300
  let turns = $state<(Turn & { lag?: number })[]>([])
  let took = $state<number | null>(null)
  let error = $state<string | null>(null)
  let box = $state<HTMLElement | null>(null)
  let first = true

  async function pull() {
    try {
      const got = await getTurns(soul)
      error = null
      took = got.took_ms
      const have = new Set(turns.map((t) => t.id))
      const fresh = got.turns.filter((t) => !have.has(t.id))
      if (!fresh.length) { first = false; return }
      // Delay from a turn being said to first seen here: only for turns that
      // arrive while this column is open, never finer than the 3 s poll.
      const now = Date.now()
      const add = fresh.map((t) => (first ? t : { ...t, lag: Math.max(0, Math.round((now - Date.parse(t.at)) / 1000)) }))
      first = false
      const atBottom = !box || box.scrollHeight - box.scrollTop - box.clientHeight < 60
      turns = [...turns, ...add].slice(-KEPT)
      if (atBottom) {
        await tick()
        if (box) box.scrollTop = box.scrollHeight
      }
    } catch (e) {
      error = String((e as Error).message ?? e)
    }
  }

  $effect(() => {
    void soul
    untrack(() => {
      turns = []
      first = true
      pull()
    })
    const t = setInterval(pull, 3000)
    return () => clearInterval(t)
  })

  // Names, not roles, per goodlux: the reader is "you", this soul is its
  // name, another soul the name it gave.
  const label = (t: Turn) =>
    t.kind === 'soul' ? `${name} said`
    : t.kind === 'tool call' ? `${name} used a tool`
    : t.kind === 'person' ? 'you said'
    : t.kind === 'tool output' ? 'a tool answered'
    : t.kind === 'another soul' ? `${t.from ?? 'another soul'} said`
    : 'a note from the harness'
  const clock = (at: string) => new Date(at).toLocaleTimeString()

  /** Cut a text into plain runs and the things worth picking out. */
  const MARKS = /(<[a-z-]+\/[A-Za-z]+\/[^>\s]+>)|(https?:\/\/[^\s)"'<>]+)|((?:~|\.{0,2})\/[\w.@-]+(?:\/[\w.@-]+)+)/g
  function runs(text: string): { text: string; mark?: 'address' | 'web' | 'path' }[] {
    const out: { text: string; mark?: 'address' | 'web' | 'path' }[] = []
    let from = 0
    for (const m of text.matchAll(MARKS)) {
      if (m.index > from) out.push({ text: text.slice(from, m.index) })
      out.push({ text: m[0], mark: m[1] ? 'address' : m[2] ? 'web' : 'path' })
      from = m.index + m[0].length
    }
    if (from < text.length) out.push({ text: text.slice(from) })
    return out
  }
</script>

<aside class="turns">
  <h2>Ravel: newest turns</h2>
  <p class="note">
    Each turn is shown when it is found in this soul's Ravel graph. Asked every 3 seconds{#if took != null}; Ravel last answered in <b>{took} ms</b>{/if}.
    Ravel stores only "user" or "assistant" for each turn. Which "user" turns are you, a tool or another soul is worked out by CoPIA.
  </p>
  <p class="key">
    <span class="k person">you</span><span class="k soul">{name}</span><span class="k tool-call">tool used</span><span class="k tool-output">tool answer</span><span class="k another-soul">another soul</span><span class="k harness-note">harness</span>
  </p>
  {#if error}<p class="err">{error}</p>{/if}
  <div class="list" bind:this={box}>
    {#if !turns.length && !error}<p class="note">No turns yet.</p>{/if}
    {#each turns as t (t.id)}
      <div class="turn {t.kind.replace(' ', '-')}" class:arrived={t.lag != null}>
        <div class="head">
          <span class="when">{clock(t.at)}</span>
          <span class="what">{label(t)}</span>
          {#if t.lag != null}<span class="lag" title="how long after it was said this turn was first found in the graph; never finer than the 3 seconds between asks">in the graph {t.lag} s later</span>{/if}
        </div>
        {#if t.kind === 'tool call'}
          <p class="none">Ravel does not yet store which tool, or what was asked of it.</p>
        {:else}
          <pre>{#each runs(t.text) as r}{#if r.mark}<span class={r.mark}>{r.text}</span>{:else}{r.text}{/if}{/each}{#if t.length > t.text.length}<span class="more"> … {t.length.toLocaleString()} characters in all</span>{/if}</pre>
        {/if}
      </div>
    {/each}
  </div>
</aside>

<style>
  /* Laid over the board's right edge, half see-through, so panels show
     behind it and it takes no room from them. */
  .turns { position: absolute; top: 0; right: 0; bottom: 0; z-index: 2000; width: 400px; display: flex; flex-direction: column; min-height: 0; border-left: 1px solid var(--rule-strong); padding: 0.6rem 0 0 0.8rem; background: color-mix(in oklab, var(--paper), transparent 50%); backdrop-filter: blur(3px); }
  h2 { font-family: var(--display); font-size: 1rem; margin: 0 0 0.4rem; }
  .note { color: var(--ink-faint); font-size: 0.74rem; margin: 0 0.8rem 0.5rem 0; line-height: 1.35; }
  .note b { color: var(--ink-soft); font-weight: 600; }
  .err { color: var(--warn); font-size: 0.8rem; white-space: pre-wrap; margin: 0 0.8rem 0.5rem 0; }
  .key { display: flex; flex-wrap: wrap; gap: 0.2rem 0.7rem; margin: 0 0.8rem 0.5rem 0; font-size: 0.7rem; }
  .k { color: var(--c); }
  .k::before { content: '■ '; }
  .list { flex: 1; min-height: 0; overflow: auto; padding-right: 0.8rem; }
  .person { --c: var(--tint-photo); }
  .soul { --c: var(--tint-caption); }
  .tool-call { --c: #9a7bd0; }
  .tool-output { --c: #6f9bd8; }
  .another-soul { --c: var(--tint-request); }
  .harness-note { --c: #8a867e; }
  .turn { border-left: 3px solid var(--c); padding: 0.3rem 0 0.35rem 0.55rem; margin-bottom: 0.45rem; }
  .turn.arrived { animation: arrive 2.5s ease-out; }
  @keyframes arrive { from { background: color-mix(in oklab, var(--c), transparent 70%); } to { background: transparent; } }
  .head { display: flex; flex-wrap: wrap; gap: 0.1rem 0.6rem; align-items: baseline; font-size: 0.7rem; }
  .when { font-family: var(--mono); color: var(--ink-faint); }
  .what { color: var(--c); font-weight: 600; }
  .lag { color: var(--tint-date); }
  pre { margin: 0.2rem 0 0; white-space: pre-wrap; word-break: break-word; font-size: 0.76rem; line-height: 1.35; max-height: 9.5em; overflow: hidden; color: color-mix(in oklab, var(--c), #e4dfd3 55%); font-family: inherit; }
  .tool-output pre, .harness-note pre { font-family: var(--mono); font-size: 0.68rem; max-height: 5.5em; color: color-mix(in oklab, var(--c), #757169 40%); }
  .none { margin: 0.15rem 0 0; font-size: 0.7rem; color: var(--ink-faint); }
  .address { color: var(--tint-photo); }
  .web { color: var(--hit); }
  .path { color: var(--tint-date); }
  .more { color: var(--ink-faint); font-style: italic; }
</style>
