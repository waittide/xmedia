<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuAlertCircle, LuCheck, LuRefreshCw } from 'vue-icons-plus/lu'
import { useActionFeedback } from '@/composables/useActionFeedback'
import { Button } from './button'

const props = withDefaults(
  defineProps<{
    action: () => unknown | Promise<unknown>
    busy?: boolean
    title?: string
    size?: 'sm' | 'md'
    variant?: 'surface' | 'ghost'
    minSpinMs?: number
  }>(),
  {
    busy: false,
    title: undefined,
    size: 'md',
    variant: 'surface',
    minSpinMs: 360,
  },
)

const { t } = useI18n()
const feedback = useActionFeedback()

const isSpinning = computed(() => feedback.running.value || props.busy)

const effectiveTitle = computed(() => {
  if (isSpinning.value) return t('common.refreshing')
  if (feedback.done.value) return t('common.refreshed')
  if (feedback.errored.value) return t('common.refreshFailed')
  return props.title || t('common.refresh')
})

const iconClasses = computed(() => (props.size === 'sm' ? 'size-3.5' : 'size-4'))

function handleClick(): void {
  if (isSpinning.value) return
  void feedback.run(props.action, { minSpinMs: props.minSpinMs })
}
</script>

<template>
  <Button
    :variant="variant === 'ghost' ? 'ghost' : 'outline'"
    :size="size === 'sm' ? 'icon-sm' : 'icon'"
    :disabled="isSpinning"
    :title="effectiveTitle"
    :aria-label="effectiveTitle"
    :class="[
      feedback.done.value ? 'border-success/40 bg-success/10 text-success' : '',
      feedback.errored.value ? 'border-destructive/40 bg-destructive/10 text-destructive' : '',
    ]"
    @click="handleClick"
  >
    <LuCheck v-if="feedback.done.value && !isSpinning" :class="iconClasses" aria-hidden="true" />
    <LuAlertCircle v-else-if="feedback.errored.value && !isSpinning" :class="iconClasses" aria-hidden="true" />
    <LuRefreshCw v-else :class="[iconClasses, isSpinning ? 'animate-spin' : '']" aria-hidden="true" />
  </Button>
</template>
