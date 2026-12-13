<script lang="ts">
  // One Pan picture in a panel. A file the browser will not show as an
  // image is tried as a video, because a Pan store holds both.
  // Its id and copy buttons are in the panel's title bar.
  import { mediaUrl } from '../gallery/api'

  let { soul, id, video = false }: { soul: string; id: string; video?: boolean } = $props()
  // svelte-ignore state_referenced_locally
  let asVideo = $state(video)
  let failed = $state(false)
  const src = $derived(mediaUrl(soul, id))
</script>

<div class="pic">
  {#if failed}
    <p class="err">Pan picture {id} could not be shown.</p>
  {:else if asVideo}
    <!-- svelte-ignore a11y_media_has_caption -->
    <video {src} controls loop autoplay muted playsinline onerror={() => (failed = true)}></video>
  {:else}
    <img {src} alt="" draggable="false" onerror={() => (asVideo = true)} />
  {/if}
</div>

<style>
  .pic { position: absolute; inset: 0; background: var(--stage); display: flex; align-items: center; justify-content: center; }
  img, video { max-width: 100%; max-height: 100%; object-fit: contain; display: block; }
  .err { color: var(--warn); }
  .bar { position: absolute; left: 0; right: 0; top: 0; display: flex; gap: 0.6rem; align-items: center; padding: 0.35rem 0.6rem 0.9rem; background: linear-gradient(rgba(0, 0, 0, 0.7), transparent); }
  code { font-family: var(--mono); font-size: 0.82rem; color: var(--tint-photo); }
</style>
