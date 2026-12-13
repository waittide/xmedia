<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import MobilePageBack from '../MobilePageBack.vue'
import { cn } from '@/lib/utils'
const props = defineProps<{ class?: HTMLAttributes['class'] }>()
</script>
<template>
  <div data-slot="sheet-header" :class="cn('flex min-w-0 flex-col gap-1 border-b border-border px-5 py-4 pr-12 shrink-0', props.class)">
    <MobilePageBack />
    <slot />
  </div>
</template>
