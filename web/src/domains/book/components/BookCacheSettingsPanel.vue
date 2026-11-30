<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { LuInfo, LuRotateCw } from 'vue-icons-plus/lu'
import { AppSlider, MdButton, MdTextField } from '@/components/ui'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import { DEFAULT_BOOK_PREFS, usePreferencesStore } from '@/stores/preferences'

const CONCURRENCY_PRESETS = [1, 2, 4, 8, 12, 16] as const
const INTERVAL_PRESETS = [0, 40, 100, 250, 500, 1000] as const

const { t } = useI18n()
const preferencesStore = usePreferencesStore()

const concurrency = computed<number>(() => preferencesStore.reader.cache_concurrency ?? 4)
const intervalMs = computed<number>(() => preferencesStore.reader.cache_interval_ms ?? 40)

const intervalInput = ref(String(intervalMs.value))

watch(intervalMs, (val) => {
  intervalInput.value = String(val)
})

const isModified = computed(
  () =>
    concurrency.value !== DEFAULT_BOOK_PREFS.cache_concurrency ||
    intervalMs.value !== DEFAULT_BOOK_PREFS.cache_interval_ms,
)

function setConcurrency(val: number, immediate = false): void {
  const clamped = Math.min(16, Math.max(1, Math.round(val)))
  preferencesStore.updateReaderPreferences(
    { cache_concurrency: clamped },
    immediate ? { immediate: true, notifyOnError: true } : undefined,
  )
}

function setIntervalMs(val: number, immediate = false): void {
  const clamped = Math.min(10_000, Math.max(0, Math.round(val)))
  intervalInput.value = String(clamped)
  preferencesStore.updateReaderPreferences(
    { cache_interval_ms: clamped },
    immediate ? { immediate: true, notifyOnError: true } : undefined,
  )
}

function commitIntervalInput(): void {
  const parsed = Number.parseInt(intervalInput.value, 10)
  if (!Number.isFinite(parsed)) {
    intervalInput.value = String(intervalMs.value)
    return
  }
  setIntervalMs(parsed, true)
}

function flushSync(): void {
  void preferencesStore.flushPendingSync()
}

function resetCacheDefaults(): void {
  preferencesStore.updateReaderPreferences(
    {
      cache_concurrency: DEFAULT_BOOK_PREFS.cache_concurrency,
      cache_interval_ms: DEFAULT_BOOK_PREFS.cache_interval_ms,
    },
    { immediate: true, notifyOnError: true },
  )
}
</script>

<template>
  <div data-book-cache-settings class="flex flex-col gap-4 sm:gap-5">
    <!-- Concurrency Card -->
    <section class="space-y-3 rounded-corner-lg bg-surface-container-low p-4 sm:p-5">
      <div class="flex items-center justify-between gap-3">
        <div>
          <h3 class="text-title-small text-on-surface">
            {{ t('reader.cache.concurrencyLabel') }}
          </h3>
          <p class="text-body-small mt-0.5 text-on-surface-variant">
            {{ t('reader.cache.concurrencyHint') }}
          </p>
        </div>
        <span
          class="text-label-large shrink-0 rounded-corner-full bg-secondary-container px-3 py-1 font-mono tabular-nums text-on-secondary-container"
        >
          {{ t('reader.cache.concurrencyUnit', { count: concurrency }) }}
        </span>
      </div>

      <AppSlider
        :model-value="concurrency"
        :min="1"
        :max="16"
        :step="1"
        :aria-label="t('reader.cache.concurrencyLabel')"
        @update:model-value="(v) => setConcurrency(v)"
        @commit="flushSync"
      />

      <div class="flex flex-wrap items-center gap-2 pt-0.5">
        <button
          v-for="preset in CONCURRENCY_PRESETS"
          :key="`conc-${preset}`"
          type="button"
          :aria-pressed="concurrency === preset"
          class="md-state text-label-medium inline-flex h-8 cursor-pointer items-center rounded-corner-full border px-3 font-mono tabular-nums transition-colors"
          :class="
            concurrency === preset
              ? 'border-primary bg-secondary-container text-on-secondary-container'
              : 'border-outline-variant text-on-surface-variant hover:border-outline hover:text-on-surface'
          "
          @click="setConcurrency(preset, true)"
        >
          {{ preset }}
        </button>
      </div>
    </section>

    <!-- Interval Card -->
    <section class="space-y-3 rounded-corner-lg bg-surface-container-low p-4 sm:p-5">
      <div class="flex flex-wrap items-start justify-between gap-3">
        <div class="min-w-0 flex-1">
          <h3 class="text-title-small text-on-surface">
            {{ t('reader.cache.intervalLabel') }}
          </h3>
          <p class="text-body-small mt-0.5 text-on-surface-variant">
            {{ t('reader.cache.intervalHint') }}
          </p>
        </div>

        <form class="flex shrink-0 items-center gap-1.5" @submit.prevent="commitIntervalInput">
          <div class="w-24">
            <MdTextField
              v-model="intervalInput"
              type="number"
              inputmode="numeric"
              size="sm"
              min="0"
              max="10000"
              step="10"
              :aria-label="t('reader.cache.intervalLabel')"
              @blur="commitIntervalInput"
            />
          </div>
          <span class="text-label-medium font-mono text-on-surface-variant">ms</span>
        </form>
      </div>

      <AppSlider
        :model-value="Math.min(2000, intervalMs)"
        :min="0"
        :max="2000"
        :step="20"
        :aria-label="t('reader.cache.intervalLabel')"
        @update:model-value="(v) => setIntervalMs(v)"
        @commit="flushSync"
      />

      <div class="flex flex-wrap items-center gap-2 pt-0.5">
        <button
          v-for="preset in INTERVAL_PRESETS"
          :key="`int-${preset}`"
          type="button"
          :aria-pressed="intervalMs === preset"
          class="md-state text-label-medium inline-flex h-8 cursor-pointer items-center rounded-corner-full border px-3 font-mono tabular-nums transition-colors"
          :class="
            intervalMs === preset
              ? 'border-primary bg-secondary-container text-on-secondary-container'
              : 'border-outline-variant text-on-surface-variant hover:border-outline hover:text-on-surface'
          "
          @click="setIntervalMs(preset, true)"
        >
          {{ preset }} ms
        </button>
      </div>
    </section>

    <!-- Precedence Note -->
    <div
      class="text-body-small flex items-start gap-2.5 rounded-corner-md bg-surface-container px-4 py-3 text-on-surface-variant"
    >
      <LuInfo class="mt-0.5 h-4 w-4 shrink-0 text-primary" aria-hidden="true" />
      <span>{{ t('reader.cache.precedenceNote') }}</span>
    </div>

    <div v-if="isModified" class="flex justify-end">
      <MdButton variant="text" :icon="LuRotateCw" @click="resetCacheDefaults">
        {{ t('reader.cache.resetDefaults') }}
      </MdButton>
    </div>
  </div>
</template>
