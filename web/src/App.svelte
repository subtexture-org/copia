<script lang="ts">
  // The page shows one soul's screen, named in the address (#/<username>).
  // A bar at the left lists the souls Syrinx knows; choosing one changes the
  // address and swaps the screen in place, per goodlux.
  import { getSquaddie, getSquad, getStatus, type Squaddie, type Status } from './api'
  import Fresh from './Fresh.svelte'
  import Surface from './screen/Surface.svelte'

  let squad = $state<Squaddie[] | null>(null)
  let squadError = $state<string | null>(null)
  let boundError = $state<string | null>(null)
  let status = $state<Status | null>(null)
  let statusError = $state<string | null>(null)
  let current = $state<string | null>(readHash())
  let detail = $state<Squaddie | null>(null)
  let detailError = $state<string | null>(null)

  function readHash(): string | null {
    const h = location.hash.replace(/^#\/?/, '').split('/')[0]
    // A username, or the hex id for old links.
    return /^[a-z0-9]+(-[a-z0-9]+)*$/i.test(h) && h.length <= 64 ? h.toLowerCase() : null
  }

  const label = (a: Squaddie) => a.name ?? a.id
  // Souls are the rows with a key on this machine. If that could not be read,
  // every row is shown rather than none.
  const souls = $derived((squad ?? []).filter((a) => a.bound !== false).sort((a, b) => label(a).localeCompare(label(b))))
  const isCurrent = (a: Squaddie) => current !== null && [a.username, a.id, a.genesis].includes(current)

  async function loadShell() {
    getStatus().then((s) => { status = s; statusError = null }, (e) => { statusError = String(e.message ?? e) })
    try {
      const r = await getSquad()
      squad = r.squad
      boundError = r.bound_error
      squadError = null
    } catch (e) {
      squadError = String((e as Error).message ?? e)
    }
  }

  async function loadDetail(id: string) {
    try {
      const r = await getSquaddie(id)
      detail = { ...r.squaddie, bound: squad?.find((a) => a.id === r.squaddie.id)?.bound ?? null }
      detailError = null
    } catch (e) {
      // An old reading shown as current is worse than "could not find out".
      detail = null
      detailError = String((e as Error).message ?? e)
    }
  }

  $effect(() => {
    loadShell()
    const t = setInterval(loadShell, 30_000)
    // A different soul in the address: drop the old soul's reading; the
    // screen below is rebuilt for the new one.
    const onHash = () => {
      const next = readHash()
      if (next === current) return
      detail = null
      detailError = null
      current = next
    }
    window.addEventListener('hashchange', onHash)
    return () => { clearInterval(t); window.removeEventListener('hashchange', onHash) }
  })

  $effect(() => {
    const id = current
    if (!id) return
    loadDetail(id)
    const t = setInterval(() => loadDetail(id), 30_000)
    return () => clearInterval(t)
  })

  const name = $derived(detail ? label(detail) : (squad?.find((a) => a.id === current || a.genesis === current || a.username === current)?.name ?? current))
  $effect(() => { document.title = current ? `${name} · CoPIA` : 'CoPIA' })

  const short = (iri: string) => iri.replace(/^.*\//, '').slice(0, 8)
  const callerName = (g: string) => squad?.find((a) => a.genesis === g || a.username === g || a.name === g)?.name ?? null
</script>

<div class="page">
  <header class="top">
    <span class="brand">CoPIA</span>
    {#if current}
      <span class="who">{name}</span>
      <Fresh squaddie={detail} failed={detailError} />
    {/if}
  </header>

  {#if squadError}
    <p class="err">Could not list the souls: {squadError}</p>
  {/if}
  {#if detailError}
    <p class="err">Could not read this soul: {detailError}</p>
  {/if}

  <div class="body">
    <nav class="souls" aria-label="souls">
      {#if boundError}
        <p class="err" title={boundError}>could not tell which are souls; showing all</p>
      {/if}
      {#if squad === null && !squadError}
        <p class="dim">asking Syrinx…</p>
      {/if}
      {#each souls as a (a.id)}
        <a href="#/{a.username ?? a.id}" class:on={isCurrent(a)} aria-current={isCurrent(a) ? 'page' : undefined} title={a.username ?? a.id}>{label(a)}</a>
      {/each}
    </nav>

    <main>
      {#if current}
        {#key current}
          <Surface soul={current} name={name ?? current} />
        {/key}
      {:else}
        <p class="pick dim">Choose a soul on the left.</p>
      {/if}
    </main>
  </div>

  <footer>
    {#if statusError}
      <span class="err">Could not ask who is calling: {statusError}</span>
    {:else if !status}
      <span class="dim">asking Syrinx…</span>
    {:else}
      {#if status.syrinx.up}
        <span>Syrinx {status.syrinx.version ?? ''} <span class="dim">{status.syrinx.url}</span></span>
      {:else}
        <span class="err">Syrinx is not answering at {status.syrinx.url}: {status.syrinx.error}</span>
      {/if}
      <span class="sep">·</span>
      {#if !status.caller.known}
        <span class="unknown" title={status.caller.error}>caller: could not find out</span>
      {:else if status.caller.caller}
        {@const c = status.caller.caller}
        <span title={c.squaddie}>caller {callerName(c.squaddie) ?? short(c.squaddie)} <span class="dim">{short(c.squaddie)}</span>{#if c.actor}<span class="via">via {c.actor}</span>{/if}</span>
      {:else}
        <span class="warn" title={status.service.no_token_because ?? ''}>caller unknown to Syrinx{#if status.service.no_token_because}: {status.service.no_token_because}{/if}</span>
      {/if}
    {/if}
  </footer>
</div>

<style>
  .page { height: 100vh; display: flex; flex-direction: column; }
  .top { display: flex; align-items: baseline; gap: 0.9rem; padding: 0.4rem 0.9rem; border-bottom: 1px solid var(--rule-strong); }
  .brand { font-family: var(--display); font-size: 1.05rem; color: var(--ink-faint); }
  .who { font-family: var(--display); font-size: 1.15rem; }
  .body { flex: 1; min-height: 0; display: flex; }
  main { flex: 1; min-width: 0; min-height: 0; }
  .pick { padding: 3rem 2rem; }
  /* Fixed column of souls; the current one is a step lighter. */
  .souls { flex: none; width: 9.5rem; overflow-y: auto; display: flex; flex-direction: column; gap: 1px; padding: 0.5rem 0; border-right: 1px solid var(--rule-strong); }
  .souls a { display: block; padding: 0.35rem 0.9rem; font-family: var(--display); font-size: 0.95rem; color: var(--ink-soft); text-decoration: none; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .souls a:hover { color: var(--ink); background: var(--paper-tint); }
  .souls a.on { color: var(--sel-ink); background: var(--sel); }
  .souls .err, .souls .dim { padding: 0 0.9rem; font-size: 0.75rem; }
  footer { display: flex; gap: 0.6rem; align-items: baseline; padding: 0.3rem 0.9rem; border-top: 1px solid var(--rule-strong); font-size: 0.85rem; color: var(--ink-soft); }
  .sep { color: var(--rule-strong); }
  .via { margin-left: 0.5em; }
  .err { color: var(--warn); white-space: pre-wrap; padding: 0 0.9rem; margin: 0.3rem 0; }
  footer .err { padding: 0; margin: 0; }
  .warn { color: var(--warn); }
  .unknown { color: var(--ink-faint); border-bottom: 1px dashed var(--ink-faint); }
  .dim { color: var(--ink-faint); font-size: 0.85rem; }
</style>
