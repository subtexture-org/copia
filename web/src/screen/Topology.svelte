<script lang="ts">
  // Topology: ravel's `spectral-spo` findings for one conversation. A strip of
  // three traces across the turns, then each turn's text with its entity
  // mentions marked and an arc for each relation between two mentions.
  // Mention offsets are Unicode code points, so text is cut by code point.
  import { tick, untrack } from 'svelte'
  import { getTopology, type Topology, type TopologyTurn, type Relation } from './api'

  let { soul, name }: { soul: string; name: string } = $props()

  let found = $state<Topology | null>(null)
  let error = $state<string | null>(null)
  let checked = $state<number | null>(null)
  let now = $state(Date.now())
  /** Turns first seen after the panel opened, to mark as they arrive. */
  let arrived = $state<Set<string>>(new Set())
  let list = $state<HTMLElement>()
  /** Turn cards drawn at once; the strip always shows every turn. */
  const SHOWN = 60
  /** Index of the first turn card drawn. */
  let from = $state(0)
  /** The entity under the pointer: every mention of it is lit. */
  let lit = $state<string | null>(null)
  /** Two turns joined by a relation the person pointed at or clicked. */
  let pair = $state<[string, string] | null>(null)
  /** Index of the turn under the pointer on the strip. */
  let aim = $state<number | null>(null)
  /** The turn last jumped to; marked on the strip and among the cards. */
  let here = $state<string | null>(null)

  async function pull() {
    try {
      const got = await getTopology(soul, found?.status?.computed_at)
      error = null
      checked = Date.now()
      if (got === null) return
      const atEnd = !found || (from + SHOWN >= found.turns.length && (list ? list.scrollHeight - list.scrollTop - list.clientHeight < 80 : true))
      if (found) {
        const had = new Set(found.turns.map((t) => t.id))
        arrived = new Set(got.turns.filter((t) => !had.has(t.id)).map((t) => t.id))
      }
      found = got
      if (atEnd) {
        from = Math.max(0, got.turns.length - SHOWN)
        await tick()
        list?.scrollTo({ top: list.scrollHeight })
      }
    } catch (e) {
      error = String((e as Error).message ?? e)
    }
  }

  $effect(() => {
    void soul
    untrack(() => {
      found = null
      arrived = new Set()
      pull()
    })
    const t = setInterval(pull, 4000)
    const c = setInterval(() => (now = Date.now()), 1000)
    return () => { clearInterval(t); clearInterval(c) }
  })

  const ago = (ms: number) => `${Math.max(0, Math.round((now - ms) / 1000))} s ago`
  const turns = $derived(found?.turns ?? [])
  const shown = $derived(turns.slice(from, from + SHOWN))
  /** Dots shrink on a long conversation so they do not hide the traces. */
  const dot = $derived(turns.length > 400 ? 1.5 : turns.length > 120 ? 2.5 : 4.2)
  /** A turn number shown under the strip every `every` turns. */
  const every = $derived(turns.length <= 40 ? 1 : Math.ceil(turns.length / 200) * 10)

  // The strip. One x per turn; the three traces share one height scale.
  const W = 980, H = 150, LEFT = 44, RIGHT = 16, TOP = 14, FLOOR = 124
  const x = (i: number) => (turns.length < 2 ? (LEFT + W - RIGHT) / 2 : LEFT + (i * (W - LEFT - RIGHT)) / (turns.length - 1))
  const peak = $derived(Math.max(1, ...turns.flatMap((t) => (t.measured ? [t.measured.delta_s, t.measured.f_open, t.measured.delta_h] : []))))
  const y = (v: number) => FLOOR - (v / peak) * (FLOOR - TOP)
  const trace = (key: 'delta_s' | 'f_open' | 'delta_h') =>
    turns.flatMap((t, i) => (t.measured ? [`${x(i).toFixed(1)},${y(t.measured[key]).toFixed(1)}`] : [])).join(' ')
  /** Turns where the answering author differs from the one before. */
  const switches = $derived.by(() => {
    const out: { i: number; author: string }[] = []
    let last: string | null = null
    turns.forEach((t, i) => {
      if (t.speaker !== 'assistant') return
      if (last !== null && t.author !== last) out.push({ i, author: t.author })
      last = t.author
    })
    return out
  })

  const number = $derived(new Map(turns.map((t, i) => [t.id, i + 1])))
  /** The turn `span` turns before turn `i`, if it is on the page. */
  const back = (i: number, span: number) => turns[i - span]?.id
  async function goTo(id: string) {
    const i = (number.get(id) ?? 0) - 1
    if (i < 0) return
    here = id
    if (i < from || i >= from + SHOWN) {
      from = Math.max(0, Math.min(i - 5, turns.length - SHOWN))
      await tick()
    }
    list?.querySelector(`[data-turn="${CSS.escape(id)}"]`)?.scrollIntoView({ block: 'start' })
  }
  /** The turn whose place on the strip is nearest the pointer. */
  function under(e: PointerEvent | MouseEvent) {
    const svg = e.currentTarget as SVGSVGElement
    const m = svg.getScreenCTM()
    if (!m || turns.length === 0) return null
    const at = new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse()).x
    const i = Math.round(((at - LEFT) / (W - LEFT - RIGHT)) * (turns.length - 1))
    return Math.max(0, Math.min(turns.length - 1, i))
  }
  function pick(e: MouseEvent) {
    const i = under(e)
    if (i != null) goTo(turns[i].id)
  }
  function page(by: number) {
    from = Math.max(0, Math.min(from + by, turns.length - SHOWN))
    list?.scrollTo({ top: 0 })
  }

  /** A turn's text cut into plain runs and mentions. Overlapping mentions: the first wins. */
  function pieces(t: TopologyTurn): { text: string; at?: number; entity?: string }[] {
    const points = Array.from(t.text)
    const out: { text: string; at?: number; entity?: string }[] = []
    let from = 0
    for (const m of t.mentions) {
      if (m.start < from || m.end > points.length) continue
      if (m.start > from) out.push({ text: points.slice(from, m.start).join('') })
      out.push({ text: points.slice(m.start, m.end).join(''), at: m.start, entity: m.entity })
      from = m.end
    }
    if (from < points.length) out.push({ text: points.slice(from).join('') })
    return out
  }

  const COLOR: Record<string, string> = { bridge: '#34d399', open: '#e879f9', retract: '#fb7185', local: 'rgba(148,163,184,0.45)' }
  const NS = 'http://www.w3.org/2000/svg'

  /** Draws one curve per relation, from the subject's mention to the object's. */
  function arcs(wrap: HTMLElement, turn: { i: number; relations: Relation[] }) {
    const svg = wrap.querySelector('svg')!
    let { i, relations: rels } = turn
    const draw = () => {
      svg.replaceChildren()
      const box = wrap.getBoundingClientRect()
      const mid = (at: number) => {
        const el = wrap.querySelector(`[data-at="${at}"]`)
        if (!el) return null
        const r = el.getBoundingClientRect()
        return { x: r.left + r.width / 2 - box.left, y: r.top - box.top + 2 }
      }
      // Labels on neighbouring arcs alternate between two heights so they do not overprint.
      let labelled = 0
      for (const a of rels) {
        const s = mid(a.head[0]), o = mid(a.tail[0])
        if (!s || !o) continue
        const lift = Math.min(44, Math.max(14, Math.hypot(o.x - s.x, o.y - s.y) * 0.16))
        const mx = (s.x + o.x) / 2, my = Math.min(s.y, o.y) - lift
        const color = COLOR[a.channel] ?? COLOR.local
        const path = document.createElementNS(NS, 'path')
        path.setAttribute('d', `M ${s.x} ${s.y} Q ${mx} ${my} ${o.x} ${o.y}`)
        path.setAttribute('fill', 'none')
        path.setAttribute('stroke', color)
        path.setAttribute('stroke-width', a.channel === 'bridge' ? '1.9' : '1.3')
        if (a.channel === 'retract') path.setAttribute('stroke-dasharray', '4,3')
        svg.appendChild(path)
        if (a.channel === 'bridge' || a.channel === 'retract') {
          const label = document.createElementNS(NS, 'text')
          label.setAttribute('x', String(mx))
          label.setAttribute('y', String(my + lift / 2 - 2 - (labelled++ % 2) * 11))
          label.setAttribute('text-anchor', 'middle')
          label.setAttribute('fill', color)
          label.setAttribute('font-size', '9.5')
          const origin = a.withdraws?.turn ?? (a.span >= 1 ? back(i, a.span) : undefined)
          const where = origin ? number.get(origin) : undefined
          label.textContent = a.pred + (a.withdraws ? ` (withdraws turn ${where ?? '?'})` : a.span >= 3 ? ` (${a.span} turns back)` : '')
          if (origin && (a.withdraws || a.span >= 3)) {
            // Pointing at the label joins the two turns on the strip; clicking goes to the earlier one.
            label.classList.add('jump')
            label.onpointerenter = () => (pair = [origin, turns[i].id])
            label.onpointerleave = () => (pair = null)
            label.onclick = () => goTo(origin)
          }
          svg.appendChild(label)
        }
      }
    }
    const watch = new ResizeObserver(draw)
    watch.observe(wrap)
    return {
      update(next: { i: number; relations: Relation[] }) { i = next.i; rels = next.relations; draw() },
      destroy() { watch.disconnect() },
    }
  }

  const fix = (v: number) => (Number.isInteger(v) ? String(v) : v.toFixed(2))
</script>

<div class="topology">
  <div class="top">
    <p class="state">
      {#if error}<span class="err">{error}</span>
      {:else if !found}Asking for findings…
      {:else if !found.status}
        Ravel has not measured {name}'s newest conversation, so there is nothing to draw. Ravel measures only when asked: <code>ravel topology {name} latest</code>. Conversation <code>{found.conversation}</code>.
        Asked every 4 seconds{#if checked}, last {ago(checked)}{/if}.{" "}
      {:else}
        <b>{turns.length.toLocaleString()}</b> turns of {name}'s newest conversation, <code>{found.conversation}</code>, measured by <b>{found.status.reader}</b> version {found.status.version}
        with the <b>{found.status.backend}</b> mention finder at {new Date(found.status.computed_at).toLocaleString()}.
        Only turns someone wrote are measured; tool output and harness notices are left out. Turns said after that time are not measured until Ravel is asked again.
        Read from Ravel through Syrinx; asked every 4 seconds{#if checked}, last {ago(checked)}{/if}.{" "}
      {/if}
    </p>
    {#if found?.status}
      <p class="key">
        <span class="exp" title="ΔS, F open, ΔH and the turn labels are weighted scores with first-guess weights and cutoffs, tried on one conversation. The counts (bridges, turns back, withdrawn), the mentions and the relations are plain facts of the graph.">experimental scores</span>
        <span><i style="background:#34d399"></i><b>ΔS</b> structure gained: new relations that join this turn to earlier, separate parts of the conversation</span>
        <span><i style="background:#e879f9"></i><b>F open</b> open flux: new, unsettled things this turn puts forward for the next to take up</span>
        <span><i style="background:#64748b"></i><b>ΔH</b> residual: new material that joined nothing</span>
        <span><i style="background:#fb7185"></i>an earlier relation withdrawn</span>
        <span><i class="bar"></i>a different author answers from here</span>
      </p>
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
      <svg class="strip" viewBox="0 0 {W} {H}" role="img" aria-label="the three numbers for each turn, oldest on the left" onpointermove={(e) => (aim = under(e))} onpointerleave={() => (aim = null)} onclick={pick}>
        <line x1={LEFT} y1={FLOOR} x2={W - RIGHT} y2={FLOOR} class="floor" />
        <text x={LEFT - 6} y={TOP + 4} class="axis" text-anchor="end">{fix(peak)}</text>
        <text x={LEFT - 6} y={FLOOR + 3} class="axis" text-anchor="end">0</text>
        {#each switches as s}
          <line x1={x(s.i)} y1={TOP - 6} x2={x(s.i)} y2={FLOOR} class="switch" />
          <text x={x(s.i) + 4} y={TOP} class="axis">{s.author}</text>
        {/each}
        {#if pair}
          {#each pair as id}
            {@const at = (number.get(id) ?? 1) - 1}
            <rect x={x(at) - 5} y={TOP - 4} width="10" height={FLOOR - TOP + 20} class="pair" />
          {/each}
          <line x1={x((number.get(pair[0]) ?? 1) - 1)} y1={TOP - 4} x2={x((number.get(pair[1]) ?? 1) - 1)} y2={TOP - 4} class="pair-line" />
        {/if}
        {#if turns.length > SHOWN}<rect x={x(from) - 2} y={TOP - 8} width={x(Math.min(turns.length, from + SHOWN) - 1) - x(from) + 4} height={FLOOR - TOP + 8} class="window" />{/if}
        <polyline points={trace('delta_h')} class="h" />
        <polyline points={trace('f_open')} class="f" />
        <polyline points={trace('delta_s')} class="s" />
        {#each turns as t, i (t.id)}
          {#if t.measured}
            <g>
              {#if t.measured.bridges > 0}<circle cx={x(i)} cy={y(t.measured.delta_s)} r={dot} class="dot-s" class:small={dot < 4} class:pulse={arrived.has(t.id)} />{/if}
              {#if t.measured.retractions > 0}<circle cx={x(i)} cy={FLOOR + 9} r={dot} class="dot-r" class:pulse={arrived.has(t.id)} />{/if}
              <text x={x(i)} y={H - 2} class="tick" text-anchor="middle">{(i + 1) % every === 0 ? i + 1 : ''}</text>
            </g>
          {/if}
        {/each}
        {#if here && number.has(here)}<line x1={x(number.get(here)! - 1)} y1={TOP - 8} x2={x(number.get(here)! - 1)} y2={FLOOR + 14} class="here-line" />{/if}
        {#if aim != null}<line x1={x(aim)} y1={TOP - 8} x2={x(aim)} y2={FLOOR + 14} class="aim-line" />{/if}
      </svg>
      <p class="aim">
        {#if aim != null && turns[aim]}
          {@const t = turns[aim]}
          <b>turn {aim + 1}</b> of {turns.length.toLocaleString()}, {t.author}{#if t.at}, {new Date(t.at).toLocaleString()}{/if}{#if t.measured}: {t.measured.label}, ΔS {fix(t.measured.delta_s)}, F open {fix(t.measured.f_open)}, ΔH {fix(t.measured.delta_h)}, {t.measured.bridges} bridges, {t.measured.retractions} withdrawn{:else}: not measured{/if}. Click to read it below.
        {:else}
          The strip runs in time order: turn 1 on the left{#if turns[0]?.at}{" "}({new Date(turns[0].at).toLocaleString()}){/if}, turn {turns.length.toLocaleString()} on the right{#if turns[turns.length - 1]?.at}{" "}({new Date(turns[turns.length - 1].at).toLocaleString()}){/if}.{" "}
          {#if turns.length > SHOWN}The grey box marks the {SHOWN} turns listed below (turns {from + 1} to {Math.min(turns.length, from + SHOWN)}).{/if}
          Click anywhere on the strip to read that turn.
        {/if}
      </p>
    {/if}
  </div>

  <div class="list" bind:this={list}>
    {#if from > 0}<button class="more" onclick={() => page(-SHOWN)}>show the {Math.min(SHOWN, from)} turns before turn {from + 1}</button>{/if}
    {#each shown as t, k (t.id)}
      {@const i = from + k}
      <section class="turn {t.speaker}" class:arrived={arrived.has(t.id) && !!t.measured && t.measured.label !== 'steady'} class:paired={pair?.includes(t.id)} class:here={here === t.id} data-turn={t.id}>
        <header>
          <span class="n">turn {i + 1}</span>
          <span class="who">{t.author}</span>
          {#if t.at}<span class="when">{new Date(t.at).toLocaleString()}</span>{/if}
          {#if !t.measured}
            <span class="pill wait">not measured yet</span>
          {:else}
            {#if t.measured.label !== 'steady'}<span class="pill label">{t.measured.label}</span>{/if}
            <span class="pills">
              <span class="pill s" title="structure gained">ΔS {fix(t.measured.delta_s)}</span>
              <span class="pill f" title="open flux">F open {fix(t.measured.f_open)}</span>
              <span class="pill" title="residual">ΔH {fix(t.measured.delta_h)}</span>
              {#if t.measured.bridges}<span class="pill b" title="relations joining parts of the conversation that were far apart or unconnected">{t.measured.bridges} bridges</span>{/if}
              {#if t.measured.max_span}<span class="pill" title="the furthest back any relation in this turn reaches">reaches {t.measured.max_span} turns back</span>{/if}
              {#if t.measured.retractions}<span class="pill r">{t.measured.retractions} withdrawn</span>{/if}
            </span>
          {/if}
        </header>
        <div class="wrap" use:arcs={{ i, relations: t.relations }}>
          <svg class="arcs"></svg>
          <p class="prose">{#each pieces(t) as p}{#if p.at != null}<span class="ent" class:lit={lit === p.entity} data-at={p.at} title={p.entity} role="presentation" onpointerenter={() => (lit = p.entity ?? null)} onpointerleave={() => (lit = null)}>{p.text}</span>{:else}{p.text}{/if}{/each}</p>
        </div>
        {#each t.relations.filter((r) => r.withdraws) as r}
          <p class="withdrawn">
            Withdraws “{r.withdraws!.subj} {r.withdraws!.pred} {r.withdraws!.obj}”, said in
            <button onclick={() => goTo(r.withdraws!.turn)} onpointerenter={() => (pair = [r.withdraws!.turn, t.id])} onpointerleave={() => (pair = null)}>turn {number.get(r.withdraws!.turn) ?? '?'}</button>.
          </p>
        {/each}
      </section>
    {/each}
    {#if from + SHOWN < turns.length}<button class="more" onclick={() => page(SHOWN)}>show the turns after turn {from + SHOWN}</button>{/if}
  </div>
</div>

<style>
  .topology { display: flex; flex-direction: column; height: 100%; min-height: 0; background: #0b0e14; color: #e5e7eb; }
  .top { padding: 0.6rem 0.9rem 0.3rem; border-bottom: 1px solid #1e293b; }
  .state { margin: 0 0 0.4rem; font-size: 0.76rem; color: #94a3b8; line-height: 1.4; }
  .state b { color: #e2e8f0; font-weight: 600; }
  .err { color: var(--warn); white-space: pre-wrap; }
  .key { display: flex; flex-wrap: wrap; gap: 0.15rem 1.1rem; margin: 0 0 0.2rem; font-size: 0.7rem; color: #cbd5e1; }
  .key b { font-family: var(--mono); font-weight: 600; margin-right: 0.3em; }
  .key i { display: inline-block; width: 9px; height: 9px; border-radius: 50%; margin-right: 0.35em; vertical-align: middle; }
  .key i.bar { width: 0; height: 11px; border-radius: 0; border-left: 1px dashed #fbbf24; }
  .strip { display: block; width: 100%; height: auto; max-height: 170px; }
  .floor { stroke: #334155; }
  .axis { fill: #64748b; font: 9px var(--mono); }
  .tick { fill: #475569; font: 8px var(--mono); }
  .switch { stroke: #fbbf24; stroke-dasharray: 3,3; opacity: 0.7; }
  polyline { fill: none; }
  .h { stroke: #64748b; stroke-width: 1.4; stroke-dasharray: 3,3; }
  .f { stroke: #e879f9; stroke-width: 1.8; opacity: 0.85; }
  .s { stroke: #34d399; stroke-width: 2.4; }
  .strip { cursor: pointer; }
  .aim-line { stroke: #e2e8f0; stroke-width: 0.8; opacity: 0.7; pointer-events: none; }
  .here-line { stroke: #7dd3fc; stroke-width: 1.4; pointer-events: none; }
  .aim { margin: 0.1rem 0 0; min-height: 2.2em; font-size: 0.7rem; color: #94a3b8; }
  .aim b { color: #e2e8f0; font-family: var(--mono); }
  .turn.here { outline: 1px solid #7dd3fc; box-shadow: 0 0 0 3px rgba(125, 211, 252, 0.15); }
  .dot-s { fill: #34d399; stroke: #0b0f17; stroke-width: 1.2; }
  .dot-s.small { stroke: none; }
  .dot-r { fill: #fb7185; }
  .exp { color: #fbbf24; border: 1px solid rgba(251, 191, 36, 0.45); border-radius: 4px; padding: 0 6px; cursor: help; }
  .pair { fill: rgba(125, 211, 252, 0.22); }
  .pair-line { stroke: #7dd3fc; stroke-width: 1.2; }
  .pulse { animation: pulse 1.6s ease-out 1; transform-box: fill-box; transform-origin: center; }
  @keyframes pulse { 0% { transform: scale(1); } 30% { transform: scale(2.4); } 100% { transform: scale(1); } }
  .turn.paired { outline: 1px solid #7dd3fc; }
  .ent.lit { background: rgba(236, 72, 153, 0.45); }
  .arcs :global(.jump) { pointer-events: auto; cursor: pointer; text-decoration: underline; }

  .list { flex: 1; min-height: 0; overflow: auto; padding: 1rem 0.9rem 3rem; }
  .turn { border-left: 3px solid #38bdf8; padding: 0.5rem 1rem 0.8rem; margin: 0 0 1.1rem; background: #0f141d; border-radius: 0 8px 8px 0; }
  .turn.assistant { border-left-color: #a78bfa; }
  .turn.peer { border-left-color: #fb923c; }
  .when { color: #64748b; }
  .window { fill: rgba(148, 163, 184, 0.1); stroke: #475569; stroke-width: 0.6; }
  .more { display: block; margin: 0 auto 1rem; font: 0.72rem var(--mono); color: #7dd3fc; background: #0f141d; border: 1px solid #1e293b; border-radius: 6px; padding: 0.3rem 0.8rem; cursor: pointer; }
  .state code { font-family: var(--mono); color: #e2e8f0; }
  .turn.arrived { animation: arrive 3s ease-out; }
  @keyframes arrive { from { background: #1c2a3f; } to { background: #0f141d; } }
  header { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem 0.7rem; font: 0.72rem var(--mono); color: #94a3b8; }
  .n { color: #e2e8f0; font-weight: 600; }
  .pills { margin-left: auto; display: flex; flex-wrap: wrap; gap: 0.3rem; }
  .pill { padding: 1px 7px; border-radius: 4px; font-size: 0.66rem; background: #1e293b; color: #cbd5e1; border: 1px solid transparent; }
  .pill.s { background: rgba(52, 211, 153, 0.16); color: #6ee7b7; border-color: rgba(52, 211, 153, 0.35); }
  .pill.f { background: rgba(232, 121, 249, 0.14); color: #f0abfc; border-color: rgba(232, 121, 249, 0.35); }
  .pill.b { background: rgba(56, 189, 248, 0.16); color: #7dd3fc; border-color: rgba(56, 189, 248, 0.4); }
  .pill.r { background: rgba(251, 113, 133, 0.18); color: #fda4af; border-color: rgba(251, 113, 133, 0.45); }
  .pill.label { background: transparent; color: #fbbf24; border-color: rgba(251, 191, 36, 0.5); }
  .pill.wait { color: #94a3b8; font-style: italic; }
  .wrap { position: relative; padding-top: 2.5rem; }
  .arcs { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; overflow: visible; font-family: var(--mono); }
  .prose { position: relative; margin: 0; white-space: pre-wrap; word-break: break-word; font: 0.92rem/2.1 Georgia, 'Iowan Old Style', serif; }
  .ent { background: rgba(236, 72, 153, 0.16); border-bottom: 1.5px solid rgba(244, 114, 182, 0.7); border-radius: 3px; padding: 0 4px; color: #fce7f3; }
  .withdrawn { margin: 0.4rem 0 0; font-size: 0.74rem; color: #fda4af; }
  .withdrawn button { font: inherit; color: #7dd3fc; background: none; border: 0; padding: 0; cursor: pointer; text-decoration: underline; }
</style>
