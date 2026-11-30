<script lang="ts">
  // A document, drawn from its markdown. The text came from a soul's repo,
  // so it is cleaned before it becomes HTML: no script in a note can run here.
  import { marked } from 'marked'
  import DOMPurify from 'dompurify'

  let { text }: { text: string } = $props()

  // The YAML block a git-lex document starts with is shown apart, folded,
  // not rendered as a run-on first paragraph.
  const parts = $derived.by(() => {
    const m = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/.exec(text)
    return m ? { front: m[1], rest: text.slice(m[0].length) } : { front: null, rest: text }
  })
  const html = $derived(DOMPurify.sanitize(marked.parse(parts.rest, { async: false, gfm: true }) as string))
</script>

<div class="doc">
  {#if parts.front}
    <details><summary>frontmatter</summary><pre>{parts.front}</pre></details>
  {/if}
  {@html html}
</div>

<style>
  .doc { padding: 0.9rem 1.2rem 2rem; line-height: 1.55; max-width: 52rem; }
  .doc :global(h1) { font-size: 1.5rem; margin: 0.6rem 0; }
  .doc :global(h2) { font-size: 1.2rem; margin: 1.2rem 0 0.4rem; }
  .doc :global(h3) { font-size: 1.02rem; margin: 1rem 0 0.3rem; }
  .doc :global(p), .doc :global(ul), .doc :global(ol) { margin: 0.5rem 0; }
  .doc :global(ul), .doc :global(ol) { padding-left: 1.4rem; }
  .doc :global(code) { font-family: var(--mono); font-size: 0.88em; }
  .doc :global(pre) { overflow-x: auto; padding: 0.6rem 0.8rem; border: 1px solid var(--rule-strong); font-size: 0.85rem; }
  .doc :global(table) { border-collapse: collapse; margin: 0.6rem 0; }
  .doc :global(th), .doc :global(td) { border: 1px solid var(--rule-strong); padding: 0.25rem 0.6rem; text-align: left; vertical-align: top; }
  .doc :global(blockquote) { margin: 0.6rem 0; padding-left: 0.9rem; border-left: 2px solid var(--rule-strong); color: var(--ink-soft); }
  .doc :global(a) { color: inherit; }
  details { margin-bottom: 0.6rem; font-size: 0.8rem; color: var(--ink-faint); }
  details pre { white-space: pre-wrap; }
</style>
