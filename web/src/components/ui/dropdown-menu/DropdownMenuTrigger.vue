<script setup lang="ts">
import { DropdownMenuTrigger } from 'reka-ui'
defineProps<{ asChild?: boolean; disabled?: boolean }>()
</script>
<template>
  <DropdownMenuTrigger data-slot="dropdown-menu-trigger" :as-child="asChild" :disabled="disabled">
    <slot />
  </DropdownMenuTrigger>
</template>
