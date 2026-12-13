<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { LuX } from 'vue-icons-plus/lu'
import { Button } from '@/components/ui'

defineProps<{ label: string }>()
const { t } = useI18n()
</script>

<template>
  <Button
    size="sm"
    variant="secondary"
    class="h-9 max-w-full rounded-full sm:h-8"
    :aria-label="[t('common.clear'), label].join(' ')"
    :title="label"
  >
    <span class="truncate">{{ label }}</span>
    <LuX class="size-3.5 text-muted-foreground" aria-hidden="true" />
  </Button>
</template>
