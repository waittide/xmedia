<script setup lang="ts">
import type { Component } from 'vue'
import { AccordionContent, AccordionHeader, AccordionItem, AccordionTrigger } from 'reka-ui'
import { LuChevronDown } from 'vue-icons-plus/lu'

defineProps<{
  value: string
  title: string
  icon?: Component
  summary?: string
}>()

// Closing the previous section can move this heading out of a short sheet.
function revealSection(event: MouseEvent): void {
  const trigger = event.currentTarget as HTMLElement
  requestAnimationFrame(() => {
    if (trigger.getAttribute('aria-expanded') !== 'true') return
    trigger.closest('[data-settings-section]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  })
}
</script>

<template>
  <AccordionItem :value="value" :data-settings-section="value" class="min-w-0">
    <AccordionHeader>
      <AccordionTrigger
        class="group flex min-h-13 w-full cursor-pointer items-center gap-3 px-3.5 py-3 text-left text-sm font-medium outline-offset-[-3px] hover:bg-muted/50 focus-visible:outline-2"
        @click="revealSection"
      >
        <component :is="icon" v-if="icon" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <span class="min-w-0 flex-1 wrap-anywhere">{{ title }}</span>
        <span v-if="summary" class="max-w-[42%] truncate text-xs font-normal text-muted-foreground">{{ summary }}</span>
        <LuChevronDown class="size-4 shrink-0 text-muted-foreground transition-transform group-data-[state=open]:rotate-180" aria-hidden="true" />
      </AccordionTrigger>
    </AccordionHeader>
    <AccordionContent class="space-y-4 px-3.5 pt-1 pb-4">
      <slot />
    </AccordionContent>
  </AccordionItem>
</template>
