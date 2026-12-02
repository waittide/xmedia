<script setup lang="ts">
import { TooltipRoot } from 'reka-ui'
defineProps<{ open?: boolean; defaultOpen?: boolean; delayDuration?: number }>()
</script>
<template>
  <TooltipRoot data-slot="tooltip" :open="open" :default-open="defaultOpen" :delay-duration="delayDuration">
    <slot />
  </TooltipRoot>
</template>
