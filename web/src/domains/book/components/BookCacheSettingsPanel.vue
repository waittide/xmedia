<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { LuInfo, LuRotateCw } from 'vue-icons-plus/lu'
import { MdButton, MdTextField } from '@/components/ui'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import {
  DEFAULT_BOOK_PREFS,
  usePreferencesStore,
} from '@/stores/preferences'

const { t } = useI18n()
const preferencesStore = usePreferencesStore()

const concurrency = computed(() => preferencesStore.reader.cache_concurrency)
const intervalMs = computed(() => preferencesStore.reader.cache_interval_ms)

const concurrencyInput = ref(String(concurrency.value))
const intervalInput = ref(String(intervalMs.value))

watch(concurrency, (val) => {
  concurrencyInput.value = String(val)
})

watch(intervalMs, (val) => {
  intervalInput.value = String(val)
})

const isModified = computed(
  () =>
    concurrency.value !== DEFAULT_BOOK_PREFS.cache_concurrency ||
    intervalMs.value !== DEFAULT_BOOK_PREFS.cache_interval_ms,
)

function clampInt(raw: string | number, min: number, max: number, fallback: number): number {
  const num = Number(raw)
  if (!Number.isFinite(num)) return fallback
  return Math.max(min, Math.min(max, Math.round(num)))
}

function commitConcurrencyInput(): void {
  const next = clampInt(
    concurrencyInput.value,
    1,
    16,
    DEFAULT_BOOK_PREFS.cache_concurrency,
  )
  concurrencyInput.value = String(next)
  preferencesStore.updateReaderPreferences(
    { cache_concurrency: next },
    { immediate: true, notifyOnError: true },
  )
}

function commitIntervalInput(): void {
  const next = clampInt(
    intervalInput.value,
    0,
    10000,
    DEFAULT_BOOK_PREFS.cache_interval_ms,
  )
  intervalInput.value = String(next)
  preferencesStore.updateReaderPreferences(
    { cache_interval_ms: next },
    { immediate: true, notifyOnError: true },
  )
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
  <div class="flex flex-col gap-4">
    <section class="divide-y divide-outline-variant/25 overflow-hidden rounded-corner-xl bg-surface-container-low">
      <!-- Concurrency Numeric Input -->
      <div class="flex flex-wrap items-center justify-between gap-3 px-4 py-4 sm:px-5">
        <div class="min-w-0 flex-1">
          <h3 class="text-title-small text-on-surface">
            {{ t('reader.cache.concurrencyLabel') }}
          </h3>
          <p class="text-body-small mt-0.5 text-on-surface-variant">
            {{ t('reader.cache.concurrencyHint') }}
          </p>
        </div>

        <form class="flex shrink-0 items-center gap-2" @submit.prevent="commitConcurrencyInput">
          <div class="w-24">
            <MdTextField
              v-model="concurrencyInput"
              type="number"
              inputmode="numeric"
              size="sm"
              min="1"
              max="16"
              step="1"
              :placeholder="String(DEFAULT_BOOK_PREFS.cache_concurrency)"
              :aria-label="t('reader.cache.concurrencyLabel')"
              @blur="commitConcurrencyInput"
            />
          </div>
          <span class="text-label-medium text-on-surface-variant">
            {{ t('reader.cache.threadsUnit') }}
          </span>
        </form>
      </div>

      <!-- Interval Numeric Input -->
      <div class="flex flex-wrap items-center justify-between gap-3 px-4 py-4 sm:px-5">
        <div class="min-w-0 flex-1">
          <h3 class="text-title-small text-on-surface">
            {{ t('reader.cache.intervalLabel') }}
          </h3>
          <p class="text-body-small mt-0.5 text-on-surface-variant">
            {{ t('reader.cache.intervalHint') }}
          </p>
        </div>

        <form class="flex shrink-0 items-center gap-2" @submit.prevent="commitIntervalInput">
          <div class="w-28">
            <MdTextField
              v-model="intervalInput"
              type="number"
              inputmode="numeric"
              size="sm"
              min="0"
              max="10000"
              step="10"
              :placeholder="String(DEFAULT_BOOK_PREFS.cache_interval_ms)"
              :aria-label="t('reader.cache.intervalLabel')"
              @blur="commitIntervalInput"
            />
          </div>
          <span class="text-label-medium font-mono text-on-surface-variant">ms</span>
        </form>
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
