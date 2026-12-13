<script lang="ts">
  // A flowchart (or any mermaid diagram), drawn from its text. The library
  // is large, so it is fetched only when the first diagram opens. A diagram
  // that does not parse shows the error and the text, never a blank panel.
  let { text, id }: { text: string; id: string } = $props()

  let svg = $state<string | null>(null)
  let error = $state<string | null>(null)

  $effect(() => {
    const src = text.replace(/^\s*```mermaid\s*\n?/, '').replace(/\n?```\s*$/, '')
    let gone = false
    svg = null
    error = null
    import('mermaid').then(async ({ default: mermaid }) => {
      mermaid.initialize({ startOnLoad: false, securityLevel: 'strict', theme: 'dark' })
      try {
        const out = await mermaid.render(`mm-${id}-${Date.now()}`, src)
        if (!gone) svg = out.svg
      } catch (e) {
        if (!gone) error = String((e as Error).message ?? e)
      }
    }, (e) => { if (!gone) error = `could not load the diagram library: ${e}` })
    return () => { gone = true }
  })
</script>

{#if error}
  <p class="err">This diagram could not be drawn: {error}</p>
  <pre>{text}</pre>
{:else if svg}
  <div class="diagram">{@html svg}</div>
{:else}
  <p class="dim">drawing…</p>
{/if}

<style>
  .diagram { padding: 0.9rem; display: flex; justify-content: center; }
  .diagram :global(svg) { max-width: 100%; height: auto; }
  .err { color: var(--warn); padding: 0.6rem 0.9rem; white-space: pre-wrap; }
  .dim { color: var(--ink-faint); padding: 0.6rem 0.9rem; }
  pre { padding: 0 0.9rem; white-space: pre-wrap; font-size: 0.85rem; }
</style>
