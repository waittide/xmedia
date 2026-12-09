<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuAlertCircle, LuRefreshCw } from 'vue-icons-plus/lu'
import { Alert, Button } from '@/components/ui'

const props = withDefaults(
  defineProps<{
    title?: string
    message?: string | null
    retryLabel?: string
    retrying?: boolean
    showRetry?: boolean
    compact?: boolean
  }>(),
  {
    title: '',
    message: null,
    retryLabel: '',
    retrying: false,
    showRetry: true,
    compact: false,
  },
)

const emit = defineEmits<{
  retry: []
}>()

const { t } = useI18n()

const resolvedTitle = computed(() => props.title || t('common.error'))
const resolvedRetryLabel = computed(() => props.retryLabel || t('repository.retryBtn'))
</script>

<template>
  <Alert
    v-if="compact"
    variant="destructive"
    class="flex flex-wrap items-center justify-between gap-3"
  >
    <div class="flex min-w-0 flex-1 items-start gap-2.5">
      <LuAlertCircle class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
      <div class="min-w-0 flex-1">
        <p class="text-sm font-medium">{{ resolvedTitle }}</p>
        <p v-if="message" class="mt-0.5 text-xs break-words opacity-90">{{ message }}</p>
        <slot />
      </div>
    </div>

    <div v-if="showRetry || $slots.action" class="flex shrink-0 items-center gap-2">
      <slot name="action" />
      <Button
        v-if="showRetry"
        variant="outline"
        size="sm"
        :loading="retrying"
        @click="emit('retry')"
      >
        <LuRefreshCw v-if="!retrying" class="size-3.5" />
        <span>{{ resolvedRetryLabel }}</span>
      </Button>
    </div>
  </Alert>

  <div
    v-else
    role="alert"
    aria-live="assertive"
    class="flex flex-col items-center justify-center rounded-lg border border-border bg-card px-6 py-12 text-center"
  >
    <div
      class="mb-4 flex size-12 items-center justify-center rounded-lg border border-destructive/30 bg-destructive/10 text-destructive"
      aria-hidden="true"
    >
      <LuAlertCircle class="size-5" />
    </div>

    <h3 class="text-sm font-semibold text-foreground">{{ resolvedTitle }}</h3>

    <p v-if="message" class="mt-1.5 max-w-md text-sm break-words text-muted-foreground">
      {{ message }}
    </p>

    <slot />

    <div v-if="showRetry || $slots.action" class="mt-5 flex flex-wrap items-center justify-center gap-2">
      <Button
        v-if="showRetry"
        variant="outline"
        size="sm"
        :loading="retrying"
        @click="emit('retry')"
      >
        <LuRefreshCw v-if="!retrying" class="size-3.5" />
        <span>{{ resolvedRetryLabel }}</span>
      </Button>
      <slot name="action" />
    </div>
  </div>
</template>
