<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { DialogDescription } from 'reka-ui'
import { cn } from '@/lib/utils'
const props = defineProps<{ class?: HTMLAttributes['class'] }>()
</script>
<template>
  <DialogDescription data-slot="sheet-description" :class="cn('text-muted-foreground text-xs', props.class)">
    <slot />
  </DialogDescription>
</template>
