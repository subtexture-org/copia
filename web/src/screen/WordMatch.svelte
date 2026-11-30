<script lang="ts">
  // Word match: past turns in this soul's Ravel store containing words from
  // the person's newest message. Words, not meaning: Ravel has no semantic
  // search. The panel shows the message, the picked words, when Ravel was
  // searched, the ten turns returned and which words each holds.
  import { untrack } from 'svelte'
  import { getWordMatch, type Found } from './api'

  let { soul, name }: { soul: string; name: string } = $props()

  let found = $state<Found | null>(null)
  let loaded = $state(false)
  let error = $state<string | null>(null)
  let count = $state(0)
  let checked = $state<number | null>(null)
  let now = $state(Date.now())
  /** Asked for over half a second: the whole store is being read. */
  let searching = $state(false)
  let showQuery = $state(false)

  async function pull() {
    const slow = setTimeout(() => (searching = true), 500)
    try {
      const got = await getWordMatch(soul)
      error = null
      loaded = true
      checked = Date.now()
      if (got && found && got.asked === found.asked) return
      if (got) count += 1
      found = got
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
      found = null
      loaded = false
      count = 0
      pull()
    })
    const t = setInterval(pull, 4000)
    const c = setInterval(() => (now = Date.now()), 1000)
    return () => { clearInterval(t); clearInterval(c) }
  })

  const clock = (s: number) => new Date(s * 1000).toLocaleTimeString()
  const ago = (ms: number) => {
    const s = Math.max(0, Math.round((now - ms) / 1000))
    return s < 90 ? `${s} s ago` : `${Math.round(s / 60)} min ago`
  }
  const day = (at: string) => new Date(at).toLocaleString([], { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })

  /** The text cut into pieces, the picked words marked. */
  function pieces(text: string, words: string[]): { t: string; hit: boolean }[] {
    if (!words.length) return [{ t: text, hit: false }]
    const re = new RegExp(`(${words.join('|')})`, 'gi')
    return text.split(re).filter((t) => t !== '').map((t) => ({ t, hit: words.includes(t.toLowerCase()) }))
  }
</script>

<div class="wm">
  {#if error}
    <p class="err">The search could not be run: {error}</p>
  {/if}
  {#if !loaded}
    {#if !error}<p class="dim">reading your newest message from Ravel…</p>{/if}
  {:else if !found}
    <p class="dim">Ravel holds no message from you among this soul's newest 500 turns, so nothing was searched.</p>
  {:else}
    <section class="when">
      <p class="state" class:busy={searching} class:fresh={!searching && now - found.asked * 1000 < 15000}>
        {#if searching}
          SEARCHING RAVEL NOW
        {:else if now - found.asked * 1000 < 15000}
          NEW RESULTS · {ago(found.asked * 1000)}
        {:else}
          waiting for your next message · these results are from {ago(found.asked * 1000)}
        {/if}
      </p>
      <p class="line">
        <b>Search {count}</b> since this panel opened · Ravel was searched at <b>{clock(found.asked)}</b> · Ravel answered in <b>{(found.took_ms / 1000).toFixed(2)} s</b>
      </p>
      <p class="line dim">
        What starts a search: every 4 seconds CoPIA reads your newest message from Ravel. If it is a new one, Ravel is searched once. Nothing else starts one. Ravel was last read {checked ? ago(checked) : 'never'}. A message reaches Ravel up to a minute or two after it is said.
      </p>
    </section>

    <h3>Your message the words came from <span class="dim">· {day(found.message_at)}</span></h3>
    <pre class="message">{#each pieces(found.message.slice(0, 1500), found.words) as p}{#if p.hit}<mark>{p.t}</mark>{:else}{p.t}{/if}{/each}{#if found.message.length > 1500}…{/if}</pre>

    <h3>The words searched for</h3>
    <p>
      {#each found.words as w}<span class="word">{w}</span>{/each}
      {#if !found.words.length}<span class="dim">None: the message held no word of 4 letters or more that is not a very common one. Nothing was searched.</span>{/if}
    </p>
    <p class="dim">
      How they are picked: words of 4 letters or more, very common ones dropped, then the 5 longest. This matches words, not meaning. A turn matches if it holds any one of them. Turns from the {found.recent_hours} hours before your message are left out, because they are this same conversation.
      <button class="link" onclick={() => (showQuery = !showQuery)}>{showQuery ? 'hide' : 'show'} the exact question sent to Ravel</button>
    </p>
    {#if showQuery}<pre class="query">{found.query}</pre>{/if}

    <h3>The {found.matches.length} turns that came back <span class="dim">· most words matched first, then newest first</span></h3>
    {#each found.matches as m, i (m.id)}
      <div class="match" class:person={m.role !== 'assistant'}>
        <p class="head">
          <b>{i + 1}</b> · holds {m.words.length} of {found.words.length}: {m.words.join(', ')} ·
          {day(m.at)} · {m.role === 'assistant' ? name : 'you, a tool or another soul (Ravel cannot tell yet)'} · {m.length.toLocaleString()} characters · <code>{m.id}</code>
        </p>
        <pre>{#each pieces(m.near, found.words) as p}{#if p.hit}<mark>{p.t}</mark>{:else}{p.t}{/if}{/each}</pre>
      </div>
    {/each}
    {#if !found.matches.length && found.words.length}
      <p class="dim">No past turn holds any of these words.</p>
    {/if}
  {/if}
</div>

<style>
  .wm { position: absolute; inset: 0; overflow: auto; padding: 0.6rem 0.8rem; font-size: 0.8rem; line-height: 1.4; color: var(--ink-soft); background: var(--paper); }
  h3 { font-family: var(--display); font-size: 0.86rem; margin: 0.7rem 0 0.3rem; color: var(--ink); font-weight: 600; }
  h3 .dim { font-family: var(--body, inherit); font-weight: 400; font-size: 0.76rem; }
  p { margin: 0 0 0.3rem; }
  b { color: var(--ink); font-weight: 600; }
  .dim { color: var(--ink-faint); }
  .err { color: var(--warn); white-space: pre-wrap; }
  .when { border-bottom: 1px solid var(--rule); padding-bottom: 0.4rem; }
  .line { margin: 0 0 0.15rem; }
  .state { display: inline-block; margin: 0 0 0.35rem; padding: 0.15rem 0.5rem; border: 1px solid var(--rule-strong); font-family: var(--mono); font-size: 0.74rem; color: var(--ink-faint); }
  .state.busy { background: #ffd76a; color: #000; border-color: #ffd76a; font-weight: 700; animation: blink 0.7s steps(2) infinite; }
  .state.fresh { background: var(--tint-date); color: #000; border-color: var(--tint-date); font-weight: 700; }
  @keyframes blink { 50% { opacity: 0.45; } }
  pre { margin: 0; white-space: pre-wrap; word-break: break-word; font-family: var(--mono); font-size: 0.7rem; line-height: 1.35; color: var(--ink-soft); }
  .message { border-left: 3px solid var(--tint-photo); padding-left: 0.5rem; max-height: 9rem; overflow: auto; }
  .query { border: 1px solid var(--rule); padding: 0.4rem; margin-bottom: 0.4rem; }
  .word { display: inline-block; margin: 0 0.3rem 0.2rem 0; padding: 0.05rem 0.45rem; background: #ffd76a; color: #000; font-family: var(--mono); font-size: 0.74rem; }
  mark { background: #ffd76a; color: #000; padding: 0 0.1rem; }
  .link { border: 0; background: none; padding: 0; color: var(--tint-date); cursor: pointer; font: inherit; text-decoration: underline; }
  .match { border-left: 3px solid var(--tint-caption); padding-left: 0.5rem; margin-bottom: 0.6rem; }
  .match.person { border-left-color: var(--tint-photo); }
  .head { font-family: var(--mono); font-size: 0.68rem; color: var(--ink-faint); margin: 0 0 0.1rem; }
  code { font-family: var(--mono); }
</style>
