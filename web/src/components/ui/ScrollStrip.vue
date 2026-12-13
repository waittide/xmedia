<script setup lang="ts">
import { onBeforeUnmount, onMounted, onUpdated, ref } from 'vue'

const strip = ref<HTMLElement>()
let observer: ResizeObserver | undefined
let selected: Element | null = null

function updateEdges(): void {
  const el = strip.value
  if (!el) return
  el.classList.toggle('fade-start', el.scrollLeft > 1)
  el.classList.toggle('fade-end', el.scrollWidth - el.scrollLeft > el.clientWidth + 1)
}

// Only move this strip. scrollIntoView would also move the page or dialog.
function syncSelection(resized = false): void {
  const el = strip.value
  if (!el) return
  const active = el.querySelector('[aria-selected="true"], [aria-current="true"]')
  if (active && (resized || active !== selected)) {
    const item = active.getBoundingClientRect()
    const bounds = el.getBoundingClientRect()
    if (item.left < bounds.left + 12 || item.right > bounds.right - 12) {
      el.scrollLeft += item.left - bounds.left - (bounds.width - item.width) / 2
    }
  }
  selected = active
  updateEdges()
}

onMounted(() => {
  observer = new ResizeObserver(() => syncSelection(true))
  observer.observe(strip.value!)
})
onUpdated(() => syncSelection())
onBeforeUnmount(() => observer?.disconnect())
</script>

<template>
  <div
    ref="strip"
    class="scroll-strip no-scrollbar flex min-w-0 max-w-full overflow-x-auto overscroll-x-contain"
    @scroll.passive="updateEdges"
  >
    <slot />
  </div>
</template>

<style scoped>
.scroll-strip {
  mask-image: linear-gradient(to right, transparent, black var(--start, 0px), black calc(100% - var(--end, 0px)), transparent);
}
.fade-start { --start: 14px; }
.fade-end { --end: 14px; }
</style>
