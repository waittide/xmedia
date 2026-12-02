<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { TabsContent } from 'reka-ui'
import { cn } from '@/lib/utils'

const props = defineProps<{
  value: string | number
  class?: HTMLAttributes['class']
}>()
</script>

<template>
  <TabsContent
    data-slot="tabs-content"
    :value="value"
    :class="cn('flex-1 outline-none', props.class)"
  >
    <slot />
  </TabsContent>
</template>
