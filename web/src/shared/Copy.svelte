<script lang="ts">
  // Two buttons beside a Pan id: "id" copies the bare id, "iri" its Pan
  // address <pan/Image/x>, the form pasted into a conversation with a soul.
  // Same pair as subtexture-ui's (w3bl0rd); hover text says what each copies.
  let { id, type = 'Image' }: { id: string; type?: 'Image' | 'Video' } = $props()
  const address = $derived(`<pan/${type}/${id}>`)
  let done = $state<string | null>(null)

  async function copy(e: MouseEvent, text: string) {
    e.stopPropagation()
    try {
      await navigator.clipboard.writeText(text)
    } catch {
      // No clipboard permission: fall back to a selected textarea.
      const t = document.createElement('textarea')
      t.value = text
      document.body.appendChild(t)
      t.select()
      document.execCommand('copy')
      t.remove()
    }
    done = text
    setTimeout(() => (done = null), 1200)
  }
</script>

<span class="pair" onpointerdown={(e) => e.stopPropagation()} role="presentation">
  <button class:done={done === id} onclick={(e) => copy(e, id)} title="copy {id}">{done === id ? 'copied' : 'id'}</button>
  <button class:done={done === address} onclick={(e) => copy(e, address)} title="copy {address}">{done === address ? 'copied' : 'iri'}</button>
</span>

<style>
  .pair { display: inline-flex; gap: 0.25rem; flex-shrink: 0; }
  button { border: 1px solid var(--rule-strong); background: none; color: var(--ink-soft); font-size: 0.66rem; padding: 0 0.4rem; line-height: 1.5; min-width: 2.2rem; }
  button:hover { color: var(--ink); border-color: var(--ink-faint); background: var(--paper-tint); }
  button.done { color: var(--live); border-color: var(--live); }
</style>
