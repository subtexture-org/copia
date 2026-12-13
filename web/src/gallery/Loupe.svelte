<script lang="ts">
  // Copied from subtexture-ui 75cafda (web/src/sections/pan/Loupe.svelte, w3bl0rd), without its overlays.
  // One image, as large as the stage allows. A file that will not decode as an
  // image is tried as video (a Pan store holds both). Images come pre-decoded
  // from pixels.ts; until one arrives, its thumbnail shows scaled up.
  import type { Images } from './api'
  import { mediaUrl, thumbUrl } from './api'
  import * as pixels from './pixels'
  import Badge from './Badge.svelte'

  interface Props {
    images: Images
    cursor: number
    dir: number
    onclose: () => void
  }
  let { images, cursor, dir, onclose }: Props = $props()

  let frame = $state<HTMLDivElement | null>(null)
  let sharp = $state(false)
  const thumb = new Image()
  thumb.className = 'thumb'
  thumb.draggable = false

  function show(el: HTMLElement) {
    if (!frame) return
    if (frame.firstChild !== el) frame.replaceChildren(el)
  }

  $effect(() => {
    const ids = images.ids
    const squaddie = images.squaddie
    const i = cursor
    if (!frame || i < 0 || i >= ids.length) return
    const id = ids[i]
    const ready = pixels.ready(squaddie, id)
    if (ready) {
      show(ready)
      sharp = true
    } else {
      thumb.src = thumbUrl(squaddie, id)
      show(thumb)
      sharp = false
      pixels.get(squaddie, id).ready.then(
        (img) => {
          if (images.ids[cursor] === id) {
            show(img)
            sharp = true
          }
        },
        () => {
          // Not an image the browser can decode: try it as a video.
          if (images.ids[cursor] !== id) return
          const v = document.createElement('video')
          v.src = mediaUrl(squaddie, id)
          v.controls = true
          v.loop = true
          v.autoplay = true
          v.muted = true
          v.playsInline = true
          v.onloadeddata = () => {
            if (images.ids[cursor] === id) {
              show(v)
              sharp = true
            }
          }
        },
      )
    }
    // Warm what comes next only after this one is requested, so the current
    // image is first in line.
    pixels.around(squaddie, ids, i, dir)
  })
</script>

<div class="loupe" ondblclick={onclose} role="presentation">
  <div class="frame" class:soft={!sharp} bind:this={frame}></div>
  {#if cursor >= 0 && cursor < images.ids.length}
    <Badge rating={images.rating[cursor]} flag={images.flag[cursor]} big />
  {/if}
</div>

<style>
  .loupe {
    position: absolute;
    inset: 0;
    background: var(--stage);
  }
  .frame {
    position: absolute;
    inset: 12px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .frame :global(img),
  .frame :global(video) {
    max-width: 100%;
    max-height: 100%;
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
    user-select: none;
  }
  /* The stand-in thumbnail is a third of the size: soften it slightly. */
  .frame.soft :global(img) { filter: blur(0.6px); }
</style>
