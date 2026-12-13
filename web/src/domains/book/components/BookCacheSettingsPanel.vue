<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { LuInfo, LuRotateCw } from 'vue-icons-plus/lu'
import {
  Button,
  FormField,
} from '@/components/ui'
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

<template><div class="flex flex-col gap-4">
    <section class="divide-y divide-border/25 overflow-hidden rounded-lg bg-card">
      <!-- Concurrency Numeric Input --><div class="flex flex-wrap items-center justify-between gap-3 px-4 py-4 sm:px-5">
        <div class="min-w-0 flex-[1_1_13rem] wrap-anywhere">
          <h3 class="text-sm font-medium text-foreground">
            {{ t('reader.cache.concurrencyLabel') }}
          </h3><p class="text-xs mt-0.5 text-muted-foreground">
            {{ t('reader.cache.concurrencyHint') }}
          </p>
        </div><form class="flex shrink-0 items-center gap-2" @submit.prevent="commitConcurrencyInput">
          <div class="w-24">
            <FormField size="sm" v-model="concurrencyInput" type="number" inputmode="numeric" min="1" max="16" step="1" :placeholder="String(DEFAULT_BOOK_PREFS.cache_concurrency)" :aria-label="t('reader.cache.concurrencyLabel')" @blur="commitConcurrencyInput" />
          </div><span class="text-xs font-medium text-muted-foreground">
            {{ t('reader.cache.threadsUnit') }}
          </span>
        </form>
      </div><!-- Interval Numeric Input --><div class="flex flex-wrap items-center justify-between gap-3 px-4 py-4 sm:px-5">
        <div class="min-w-0 flex-[1_1_13rem] wrap-anywhere">
          <h3 class="text-sm font-medium text-foreground">
            {{ t('reader.cache.intervalLabel') }}
          </h3><p class="text-xs mt-0.5 text-muted-foreground">
            {{ t('reader.cache.intervalHint') }}
          </p>
        </div><form class="flex shrink-0 items-center gap-2" @submit.prevent="commitIntervalInput">
          <div class="w-28">
            <FormField size="sm" v-model="intervalInput" type="number" inputmode="numeric" min="0" max="10000" step="10" :placeholder="String(DEFAULT_BOOK_PREFS.cache_interval_ms)" :aria-label="t('reader.cache.intervalLabel')" @blur="commitIntervalInput" />
          </div><span class="text-xs font-medium font-mono text-muted-foreground">ms</span>
        </form>
      </div>
    </section><!-- Precedence Note --><div
      class="text-xs flex items-start gap-2.5 rounded-md bg-muted px-4 py-3 text-muted-foreground"
    >
      <LuInfo class="mt-0.5 h-4 w-4 shrink-0 text-primary" aria-hidden="true" /><span>{{ t('reader.cache.precedenceNote') }}</span>
    </div><div v-if="isModified" class="flex justify-end">
      <Button variant="ghost" @click="resetCacheDefaults"><component :is="LuRotateCw" class="size-4 shrink-0" aria-hidden="true" />{{ t('reader.cache.resetDefaults') }}</Button>
    </div>
  </div></template>
