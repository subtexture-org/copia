<script lang="ts">
  // One page is one soul, named in the address (#78db50). No moving between
  // souls inside a page, per goodlux. With no soul named, the page lists the
  // souls on this machine, each opening its own page.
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
  const souls = $derived((squad ?? []).filter((a) => a.bound === true).sort((a, b) => label(a).localeCompare(label(b))))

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
    // A different soul in the address is a different page: load it afresh.
    const onHash = () => { if (readHash() !== current) location.reload() }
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

  <main>
    {#if current}
      <Surface soul={current} name={name ?? current} />
    {:else}
      <div class="pick">
        <h2>Whose screen?</h2>
        <p class="dim">One page is one soul. Each opens in its own browser tab.</p>
        {#if boundError}
          <p class="err">Could not tell which repos are souls: {boundError}</p>
        {/if}
        <ul>
          {#each souls as a (a.id)}
            <li><a href="#{a.username ?? a.id}" target="_blank" rel="noopener">{label(a)}</a> <span class="dim">{a.id}</span></li>
          {/each}
        </ul>
      </div>
    {/if}
  </main>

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
  main { flex: 1; min-height: 0; }
  .pick { padding: 3rem 2rem; max-width: 46rem; }
  .pick ul { list-style: none; padding: 0; margin: 1.2rem 0; }
  .pick li { margin: 0.35rem 0; }
  .pick a { font-family: var(--display); font-size: 1.1rem; color: inherit; }
  footer { display: flex; gap: 0.6rem; align-items: baseline; padding: 0.3rem 0.9rem; border-top: 1px solid var(--rule-strong); font-size: 0.85rem; color: var(--ink-soft); }
  .sep { color: var(--rule-strong); }
  .via { margin-left: 0.5em; }
  .err { color: var(--warn); white-space: pre-wrap; padding: 0 0.9rem; margin: 0.3rem 0; }
  footer .err { padding: 0; margin: 0; }
  .warn { color: var(--warn); }
  .unknown { color: var(--ink-faint); border-bottom: 1px dashed var(--ink-faint); }
  .dim { color: var(--ink-faint); font-size: 0.85rem; }
</style>
