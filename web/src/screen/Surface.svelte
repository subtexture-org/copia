<script lang="ts">
  import { untrack } from 'svelte'
  // One soul's screen: a blank surface and the panels open on it. The panel
  // list lives on the server and is polled once a second; moves, resizes and
  // closes are sent back, so the soul sees what is open and what is in front.
  import { closeAll, closePanel, getScreen, getTee, openPanel, placePanel, setCoview, setFocus, type Focus, type Line, type Panel } from './api'
  import Markdown from './Markdown.svelte'
  import Mermaid from './Mermaid.svelte'
  import Picture from './Picture.svelte'
  import Gallery from '../gallery/Gallery.svelte'
  import Phantasm from './Phantasm.svelte'
  import Phantasm2 from './Phantasm2.svelte'
  import WordMatch from './WordMatch.svelte'
  import Topology from './Topology.svelte'
  import Turns from './Turns.svelte'
  import SetView from './SetView.svelte'
  import Copy from '../shared/Copy.svelte'

  let { soul, name }: { soul: string; name: string } = $props()

  let panels = $state<Panel[]>([])
  let rev = $state(-1)
  let error = $state<string | null>(null)
  /** May the soul be told what is on this screen. The person's switch. */
  let coview = $state(false)
  let focus = $state<Focus | null>(null)
  /** The tee: what the soul was told, and what its tools looked at. */
  let lines = $state<Line[]>([])
  let teeOpen = $state(false)
  /** The column of newest Ravel turns, at the right. Open unless closed. */
  let turnsOpen = $state(true)
  let teeError = $state<string | null>(null)
  /** The picture open large in each gallery panel. */
  let looked: Record<string, string | null> = {}
  /** The picture on show in each panel, for the id in its title bar. */
  let shown = $state<Record<string, string | null>>({})
  /** Panels whose "info" box is open: what the panel does, on request. */
  let info = $state<Record<string, boolean>>({})
  /** The panel being dragged or resized, with where the pointer started. */
  let held = $state<{ id: string; mode: 'move' | 'size'; px: number; py: number; x: number; y: number; w: number; h: number } | null>(null)
  /** Panels this page has seen arrive, to mark a new one for a moment. */
  let fresh = $state<Record<string, boolean>>({})
  let known = new Set<string>()
  let first = true

  async function pull() {
    try {
      const s = await getScreen(soul)
      error = null
      if (s.rev === rev) return
      rev = s.rev
      coview = s.coview
      focus = s.focus
      // A panel in hand keeps the place the hand has given it.
      const h = held
      panels = s.panels.map((p) => (h && p.id === h.id ? (panels.find((q) => q.id === p.id) ?? p) : p))
      for (const p of s.panels) {
        if (!known.has(p.id)) {
          known.add(p.id)
          if (!first) {
            fresh[p.id] = true
            setTimeout(() => { delete fresh[p.id] }, 2500)
          }
        }
      }
      first = false
    } catch (e) {
      // The panels stay where they are, and the page says the list is stale.
      error = String((e as Error).message ?? e)
    }
  }

  async function pullTee() {
    try {
      const after = lines.length ? lines[lines.length - 1].n : 0
      const got = await getTee(soul, after)
      if (got.lines.length) lines = [...lines, ...got.lines].slice(-100)
      teeError = null
    } catch (e) {
      teeError = String((e as Error).message ?? e)
    }
  }

  // Only a change of soul reruns this. pull and pullTee read state this effect
  // clears; tracked here, they would retrigger it endlessly and freeze the page.
  $effect(() => {
    void soul
    untrack(() => {
      lines = []
      pull()
      pullTee()
    })
    const t = setInterval(pull, 1000)
    const u = setInterval(pullTee, 2000)
    return () => { clearInterval(t); clearInterval(u) }
  })

  /** The person turned to this panel: say so, with its picture if it has one. */
  function turnTo(p: Panel) {
    const media = p.kind === 'image' || p.kind === 'video' ? p.body : p.kind === 'gallery' || p.kind === 'set' ? (looked[p.id] ?? null) : null
    if (focus && focus.panel === p.id && focus.media === media) return
    setFocus(soul, { panel: p.id, media }).then(pull, () => {})
  }

  function look(p: Panel, id: string | null) {
    looked[p.id] = id
    shown[p.id] = id
    setFocus(soul, { panel: p.id, media: id }).then(pull, () => {})
  }

  const clock = (at: number) => new Date(at * 1000).toLocaleTimeString()

  const act = (p: Promise<unknown>) => p.then(pull, (e) => { error = String(e.message ?? e) })

  function grab(e: PointerEvent, p: Panel, mode: 'move' | 'size') {
    if (e.button !== 0) return
    e.preventDefault()
    // Not reordered while a panel is in hand (moving its element drops the
    // pointer); z-index draws it in front, and the server puts it last on release.
    held = { id: p.id, mode, px: e.clientX, py: e.clientY, x: p.x, y: p.y, w: p.w, h: p.h }
  }

  function drag(e: PointerEvent) {
    const h = held
    if (!h) return
    const dx = e.clientX - h.px
    const dy = e.clientY - h.py
    panels = panels.map((p) =>
      p.id !== h.id ? p
        : h.mode === 'move' ? { ...p, x: Math.max(0, h.x + dx), y: Math.max(0, h.y + dy) }
        : { ...p, w: Math.max(200, h.w + dx), h: Math.max(120, h.h + dy) },
    )
  }

  function drop() {
    const h = held
    if (!h) return
    held = null
    const p = panels.find((q) => q.id === h.id)
    if (p) act(placePanel(soul, p.id, { x: p.x, y: p.y, w: p.w, h: p.h }))
  }

  const top = $derived(held ? held.id : panels.length ? panels[panels.length - 1].id : null)
</script>

<svelte:window onpointermove={drag} onpointerup={drop} onpointercancel={drop} />

<div class="surface" class:holding={held !== null}>
  <aside class="rail">
    <button onclick={() => act(openPanel(soul, 'gallery', 'pictures'))} title="open this soul's pictures">pictures</button>
    <button onclick={() => act(openPanel(soul, 'phantasm', 'Phantasm'))} title="pictures this soul has made, chosen by what is being said in its conversation now">Phantasm</button>
    <button onclick={() => act(openPanel(soul, 'phantasm2', 'Phantasm 2'))} title="the same search as Phantasm, laid out plainly: the exact text searched, when, and the nine nearest pictures in order">Phantasm 2</button>
    <button onclick={() => act(openPanel(soul, 'wordmatch', 'word match'))} title="past turns in this soul's Ravel store that contain words from the newest thing you said">word match</button>
    <button onclick={() => act(openPanel(soul, 'topology', 'topology'))} title="Ravel's spectral-spo findings for a conversation: three numbers per turn, the things each turn mentions and the relations between them">topology</button>
    <button class:on={turnsOpen} onclick={() => (turnsOpen = !turnsOpen)} title="the newest turns in this soul's Ravel graph, added as they arrive">ravel</button>
    <button
      class:on={coview}
      onclick={() => act(setCoview(soul, !coview))}
      title={coview ? 'The soul is told what is open here when you send it a message. Click to stop.' : 'The soul is not told what is open here. Click to let it see.'}
    >{coview ? 'sharing on' : 'sharing off'}</button>
    <button class:on={teeOpen} onclick={() => (teeOpen = !teeOpen)} title="what the soul was told about this screen, and what it looked at">
      what the soul was told{#if lines.length}<span class="count">{lines.length}</span>{/if}
    </button>
    <span class="grow"></span>
    {#if panels.length}
      <button class="quiet" onclick={() => act(closeAll(soul))}>close all</button>
    {/if}
  </aside>

  <div class="under">
  <div class="stage">
  <div class="board" role="presentation">
    {#if error}
      <p class="err">Could not read what is open: {error}</p>
    {/if}
    {#if !panels.length && !error}
      <p class="empty">Nothing is open. Ask for something in the chat, and it appears here.</p>
    {/if}
    {#each panels as p, i (p.id)}
      <section
        class="panel"
        role="presentation"
        onpointerdowncapture={() => turnTo(p)}
        class:focused={focus?.panel === p.id}
        class:top={p.id === top}
        class:new={fresh[p.id]}
        style="left:{p.x}px;top:{p.y}px;width:{p.w}px;height:{p.h}px;z-index:{held?.id === p.id ? 1000 : i + 1}"
      >
        <header
          role="presentation"
          onpointerdown={(e) => grab(e, p, 'move')}
        >
          <span class="title">{p.title}</span>
          {#if p.kind === 'image' || p.kind === 'video'}
            <code class="pid">{p.body}</code><Copy id={p.body} type={p.kind === 'video' ? 'Video' : 'Image'} />
          {:else if shown[p.id]}
            <code class="pid">{shown[p.id]}</code><Copy id={shown[p.id]!} />
          {/if}
          {#if p.kind === 'phantasm' || p.kind === 'set'}
            <button class="i" class:on={info[p.id]} onpointerdown={(e) => e.stopPropagation()} onclick={() => (info[p.id] = !info[p.id])} title="what this panel does and how">info</button>
          {/if}
          <span class="by" title={new Date(p.at * 1000).toLocaleString()}>{p.by === 'soul' ? 'from the soul' : 'opened here'}</span>
          <button class="x" onpointerdown={(e) => e.stopPropagation()} onclick={() => act(closePanel(soul, p.id))} aria-label="close">×</button>
        </header>
        <div class="content" class:fill={p.kind === 'gallery' || p.kind === 'phantasm' || p.kind === 'phantasm2' || p.kind === 'wordmatch' || p.kind === 'topology' || p.kind === 'set' || p.kind === 'image' || p.kind === 'video'}>
          {#if p.kind === 'markdown'}
            <Markdown text={p.body} />
          {:else if p.kind === 'mermaid'}
            <Mermaid text={p.body} id={p.id} />
          {:else if p.kind === 'image'}
            <Picture {soul} id={p.body} />
          {:else if p.kind === 'video'}
            <Picture {soul} id={p.body} video />
          {:else if p.kind === 'gallery'}
            <Gallery squaddie={soul} active={p.id === top} onlook={(id) => look(p, id)} />
          {:else if p.kind === 'phantasm'}
            <Phantasm {soul} {name} info={info[p.id] ?? false} onshow={(id) => (shown[p.id] = id)} />
          {:else if p.kind === 'phantasm2'}
            <Phantasm2 {soul} {name} onlook={(id) => look(p, id)} />
          {:else if p.kind === 'wordmatch'}
            <WordMatch {soul} {name} />
          {:else if p.kind === 'topology'}
            <Topology {soul} {name} />
          {:else if p.kind === 'set'}
            <SetView {soul} set={p.body} info={info[p.id] ?? false} active={p.id === top} onlook={(id) => look(p, id)} />
          {:else}
            <pre class="text">{p.body}</pre>
          {/if}
        </div>
        <span
          class="corner"
          role="presentation"
          onpointerdown={(e) => grab(e, p, 'size')}
        ></span>
      </section>
    {/each}
  </div>
  {#if turnsOpen}
    <Turns {soul} {name} />
  {/if}
  </div>

  {#if teeOpen}
    <aside class="tee">
      <h2>What the soul was told, and what it looked at</h2>
      <p class="note">{coview ? 'Sharing is on. When you send the soul a message, it is told what is open here, in the words shown below.' : 'Sharing is off. The soul is told nothing about this screen.'}</p>
      {#if teeError}<p class="err">{teeError}</p>{/if}
      {#if !lines.length}<p class="note">Nothing yet.</p>{/if}
      {#each [...lines].reverse() as l (l.n)}
        <div class="line">
          <span class="when">{clock(l.at)} · {l.way === 'told' ? 'the soul was told' : `the soul looked (${l.tool})`}</span>
          <pre>{l.text}</pre>
        </div>
      {/each}
    </aside>
  {/if}
  </div>
</div>

<style>
  .surface { position: relative; display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .under { display: flex; flex: 1; min-height: 0; }
  .stage { position: relative; display: flex; flex: 1; min-width: 0; min-height: 0; }
  .surface.holding { user-select: none; }
  .surface.holding .content { pointer-events: none; }
  /* The buttons run along the top, so the whole width under them is for panels. */
  .rail { display: flex; flex-direction: row; flex-wrap: wrap; align-items: center; gap: 0.4rem; padding: 0.35rem 0.6rem; border-bottom: 1px solid var(--rule-strong); }
  .rail button { font-size: 0.8rem; }
  .rail .quiet { border: 0; background: none; color: var(--ink-faint); }
  .rail button.on { border-color: var(--ink); color: var(--ink); }
  .count { margin-left: 0.3rem; color: var(--ink-faint); }
  .grow { flex: 1; }
  .panel.focused header .title { text-decoration: underline; text-underline-offset: 3px; }
  .tee { width: 340px; flex: none; overflow: auto; border-left: 1px solid var(--rule-strong); padding: 0.6rem 0.8rem; }
  .tee h2 { font-family: var(--display); font-size: 1rem; margin: 0 0 0.4rem; }
  .tee .note { color: var(--ink-faint); font-size: 0.8rem; margin: 0 0 0.6rem; }
  .line { border-top: 1px solid var(--rule-strong); padding: 0.45rem 0; }
  .when { font-size: 0.72rem; color: var(--ink-faint); }
  .line pre { margin: 0.25rem 0 0; white-space: pre-wrap; word-break: break-word; font-size: 0.78rem; }
  .board { position: relative; flex: 1; min-width: 0; overflow: auto; }
  .empty { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; color: var(--ink-faint); margin: 0; }
  .err { color: var(--warn); padding: 0.4rem 0.9rem; margin: 0; white-space: pre-wrap; }
  .panel { position: absolute; display: flex; flex-direction: column; background: var(--paper, #151412); border: 1px solid var(--rule-strong); box-shadow: 0 6px 24px rgba(0, 0, 0, 0.45); }
  .panel.top { border-color: var(--ink-faint); }
  .panel.new { outline: 2px solid var(--ink); outline-offset: 2px; }
  header { display: flex; gap: 0.6rem; align-items: baseline; padding: 0.25rem 0.3rem 0.25rem 0.7rem; border-bottom: 1px solid var(--rule-strong); cursor: grab; user-select: none; touch-action: none; }
  header:active { cursor: grabbing; }
  .title { font-family: var(--display); font-size: 0.92rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 1; }
  .i { border: 1px solid var(--rule-strong); background: none; color: var(--ink-soft); font-size: 0.66rem; padding: 0 0.4rem; line-height: 1.5; }
  .i:hover, .i.on { color: var(--ink); border-color: var(--ink-faint); }
  .pid { font-family: var(--mono); font-size: 0.8rem; color: var(--tint-photo); }
  .by { font-size: 0.72rem; color: var(--ink-faint); white-space: nowrap; }
  .x { border: 0; background: none; font-size: 1.05rem; line-height: 1; padding: 0 0.35rem; color: var(--ink-faint); }
  .x:hover { color: var(--ink); background: none; }
  .content { position: relative; flex: 1; min-height: 0; overflow: auto; }
  .content.fill { overflow: hidden; }
  .text { margin: 0; padding: 0.8rem 1rem; white-space: pre-wrap; font-size: 0.88rem; }
  .corner { position: absolute; right: 0; bottom: 0; width: 16px; height: 16px; cursor: nwse-resize; touch-action: none;
    background: linear-gradient(135deg, transparent 50%, var(--ink-faint) 50%, var(--ink-faint) 60%, transparent 60%, transparent 75%, var(--ink-faint) 75%, var(--ink-faint) 85%, transparent 85%); }
</style>
