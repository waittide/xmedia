<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { LuLoader2 } from 'vue-icons-plus/lu'
import { cn } from '@/lib/utils'

const props = defineProps<{ class?: HTMLAttributes['class'] }>()
</script>

<template>
  <LuLoader2
    role="status"
    aria-label="Loading"
    :class="cn('size-4 animate-spin text-muted-foreground', props.class)"
  />
</template>
