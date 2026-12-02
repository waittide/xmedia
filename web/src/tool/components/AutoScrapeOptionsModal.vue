<script setup lang="ts">
import {
  Button,
  Checkbox,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuCheck,
  LuKey,
  LuSearchCheck,
  LuShieldCheck,
  LuSparkles,
} from 'vue-icons-plus/lu'
import type { MediaKind } from '@/types/api'
import { toolApi } from '../api'
import {
  buildAutoScrapeOptionsFromPrefs,
  loadAutoScrapePrefs,
  saveAutoScrapePrefs,
  saveLastAutoScrapeOptions,
} from '../autoScrapePrefs'
import type {
  AutoScrapeMatchMode,
  AutoScrapeOptionsDto,
  MediaFileEntry,
  ProviderStatusDto,
} from '../types'

const props = defineProps<{
  open: boolean
  domain: MediaKind
  entries: MediaFileEntry[]
}>()

const emit = defineEmits<{
  close: []
  start: [entries: MediaFileEntry[], options: AutoScrapeOptionsDto]
  openDryRun: [entries: MediaFileEntry[], options: AutoScrapeOptionsDto]
  openSettings: []
}>()

const { t } = useI18n()

const matchMode = ref<AutoScrapeMatchMode>('standard')
const onlyFillMissing = ref(true)
const applyCover = ref(true)
const writeSidecarLrc = ref(true)
const organizeByTemplate = ref(false)
const fieldBasic = ref(true)
const fieldSummary = ref(true)
const fieldTags = ref(true)
const fieldLyrics = ref(true)

const providers = ref<ProviderStatusDto[]>([])
const selectedProviderIds = ref<string[]>([])

const matchModes = computed(() => [
  {
    id: 'strict' as const,
    title: t('tool.modals.autoScrape.modeStrict'),
    desc: t('tool.modals.autoScrape.modeStrictDesc'),
  },
  {
    id: 'standard' as const,
    title: t('tool.modals.autoScrape.modeStandard'),
    desc: t('tool.modals.autoScrape.modeStandardDesc'),
  },
  {
    id: 'loose' as const,
    title: t('tool.modals.autoScrape.modeLoose'),
    desc: t('tool.modals.autoScrape.modeLooseDesc'),
  },
])

function loadSavedPrefs(): void {
  const parsed = loadAutoScrapePrefs()
  matchMode.value = parsed.match_mode
  onlyFillMissing.value = parsed.only_fill_missing
  applyCover.value = parsed.apply_cover
  writeSidecarLrc.value = parsed.write_sidecar_lrc
  organizeByTemplate.value = parsed.organize_by_template
  fieldBasic.value = parsed.field_basic
  fieldSummary.value = parsed.field_summary
  fieldTags.value = parsed.field_tags
  fieldLyrics.value = parsed.field_lyrics
}

function savePrefs(): void {
  saveAutoScrapePrefs({
    match_mode: matchMode.value,
    only_fill_missing: onlyFillMissing.value,
    apply_cover: applyCover.value,
    write_sidecar_lrc: writeSidecarLrc.value,
    organize_by_template: organizeByTemplate.value,
    field_basic: fieldBasic.value,
    field_summary: fieldSummary.value,
    field_tags: fieldTags.value,
    field_lyrics: fieldLyrics.value,
  })
}

let providerLoadSeq = 0

async function loadDomainProviders(): Promise<void> {
  const seq = ++providerLoadSeq
  try {
    const list = await toolApi.listProviders(undefined, props.domain)
    if (seq !== providerLoadSeq || !props.open) return
    providers.value = list
    selectedProviderIds.value = list.filter((p) => p.configured).map((p) => p.id)
  } catch {
    if (seq !== providerLoadSeq) return
    providers.value = []
    selectedProviderIds.value = []
  }
}

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      loadSavedPrefs()
      void loadDomainProviders()
    }
  },
  { immediate: true },
)

function toggleProvider(p: ProviderStatusDto): void {
  if (!p.configured) {
    emit('openSettings')
    return
  }
  if (selectedProviderIds.value.includes(p.id)) {
    if (selectedProviderIds.value.length <= 1) return
    selectedProviderIds.value = selectedProviderIds.value.filter((id) => id !== p.id)
  } else {
    selectedProviderIds.value = [...selectedProviderIds.value, p.id]
  }
}

const hasAnyFieldSelected = computed(
  () =>
    applyCover.value ||
    fieldBasic.value ||
    fieldSummary.value ||
    fieldTags.value ||
    (props.domain === 'music' && fieldLyrics.value),
)

function buildOptions(): AutoScrapeOptionsDto {
  const allConfigured = providers.value.filter((p) => p.configured).map((p) => p.id)
  const customProviders =
    selectedProviderIds.value.length > 0 && selectedProviderIds.value.length < allConfigured.length
      ? [...selectedProviderIds.value]
      : []

  return buildAutoScrapeOptionsFromPrefs(
    {
      match_mode: matchMode.value,
      only_fill_missing: onlyFillMissing.value,
      apply_cover: applyCover.value,
      write_sidecar_lrc: writeSidecarLrc.value,
      organize_by_template: organizeByTemplate.value,
      field_basic: fieldBasic.value,
      field_summary: fieldSummary.value,
      field_tags: fieldTags.value,
      field_lyrics: fieldLyrics.value,
    },
    props.domain,
    customProviders,
  )
}

function handleStart(): void {
  if (props.entries.length === 0 || !hasAnyFieldSelected.value) return
  savePrefs()
  const opts = buildOptions()
  saveLastAutoScrapeOptions(props.domain, opts)
  emit('start', props.entries, opts)
}

function handleOpenDryRun(): void {
  if (props.entries.length === 0 || !hasAnyFieldSelected.value) return
  savePrefs()
  const opts = buildOptions()
  saveLastAutoScrapeOptions(props.domain, opts)
  emit('openDryRun', props.entries, opts)
}
</script>

<template><Dialog :open="open" @update:open="(v: boolean) => { if (!v) { emit('close') } }"><DialogContent class="flex flex-col sm:max-w-xl"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuSparkles class="h-5 w-5" aria-hidden="true" /><span>{{ 
      t('tool.modals.autoScrape.title', {
        domain: t(`tool.domains.${domain}`),
        count: entries.length,
      })
     }}</span></DialogTitle><DialogDescription>{{ t('tool.modals.autoScrape.subtitle') }}</DialogDescription></div></DialogHeader><div class="space-y-5 py-2">
      <!-- 1. Match Strictness Mode --><div class="space-y-2">
        <div class="text-sm font-medium flex items-center gap-1.5 text-foreground">
          <LuShieldCheck class="h-4 w-4 text-primary" aria-hidden="true" /><span>{{ t('tool.modals.autoScrape.strictness') }}</span>
        </div><div class="grid grid-cols-1 gap-2 sm:grid-cols-3">
          <button
            v-for="m in matchModes"
            :key="m.id"
            type="button"
            class="cursor-pointer rounded-lg p-3 text-left transition"
            :class="matchMode === m.id ? 'bg-secondary text-secondary-foreground' : 'bg-background text-foreground hover:bg-card'"
            @click="matchMode = m.id"
          >
            <div class="text-xs font-medium flex items-center justify-between">
              <span>{{ m.title }}</span><LuCheck v-if="matchMode === m.id" class="h-4 w-4 text-primary" aria-hidden="true" />
            </div><p class="text-xs mt-1 leading-relaxed opacity-85">
              {{ m.desc }}
            </p>
          </button>
        </div>
      </div><!-- 2. Write Strategy --><div class="space-y-2">
        <div class="text-sm font-medium text-foreground">
          {{ t('tool.modals.autoScrape.writeStrategy') }}
        </div><div class="grid grid-cols-2 gap-2">
          <button
            type="button"
            class="cursor-pointer rounded-lg px-3.5 py-2.5 text-left transition"
            :class="onlyFillMissing ? 'bg-secondary text-secondary-foreground' : 'bg-background text-foreground hover:bg-card'"
            @click="onlyFillMissing = true"
          >
            <div class="text-xs font-medium">{{ t('tool.modals.autoScrape.fillMissingTitle') }}</div><div class="text-xs mt-0.5 opacity-85">
              {{ t('tool.modals.autoScrape.fillMissingDesc') }}
            </div>
          </button><button
            type="button"
            class="cursor-pointer rounded-lg px-3.5 py-2.5 text-left transition"
            :class="!onlyFillMissing ? 'bg-warning/15 text-warning' : 'bg-background text-foreground hover:bg-card'"
            @click="onlyFillMissing = false"
          >
            <div class="text-xs font-medium">{{ t('tool.modals.autoScrape.overwriteTitle') }}</div><div class="text-xs mt-0.5 opacity-85">
              {{ t('tool.modals.autoScrape.overwriteDesc') }}
            </div>
          </button>
        </div>
      </div><!-- 3. Field Groups & Extra Actions --><div class="space-y-2">
        <div class="text-sm font-medium text-foreground">
          {{ t('tool.modals.autoScrape.fieldsHeading') }}
        </div><div class="grid grid-cols-1 gap-2.5 rounded-lg bg-background p-3.5 sm:grid-cols-2">
          <label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-model="fieldBasic" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.autoScrape.fieldBasic') }}</span></span></label><label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-model="applyCover" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.autoScrape.fieldCover') }}</span></span></label><label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-model="fieldSummary" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.autoScrape.fieldSummary') }}</span></span></label><label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-model="fieldTags" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.autoScrape.fieldTags') }}</span></span></label><label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-if="domain === 'music'" v-model="fieldLyrics" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.autoScrape.fieldLyrics') }}</span></span></label><label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-if="domain === 'music'" v-model="writeSidecarLrc" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.autoScrape.fieldSidecarLrc') }}</span></span></label><div class="pt-2 sm:col-span-2">
            <label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-model="organizeByTemplate" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.autoScrape.organizeAfter') }}</span></span></label>
          </div>
        </div>
      </div><!-- 4. Provider Selection --><div v-if="providers.length > 0" class="space-y-2">
        <div class="flex items-center justify-between">
          <span class="text-sm font-medium text-foreground">
            {{ t('tool.modals.autoScrape.providersHeading') }}
          </span><span class="text-[11px] font-medium text-muted-foreground">
            {{
              t('tool.modals.autoScrape.selectedRatio', {
                selected: selectedProviderIds.length,
                total: providers.filter((p) => p.configured).length,
              })
            }}
          </span>
        </div><div class="flex flex-wrap gap-1.5">
          <Button size="xs" :variant="(p.configured && selectedProviderIds.includes(p.id)) ? 'default' : 'outline'" v-for="p in providers" :key="p.id" @click="toggleProvider(p)" class="h-7 rounded-md text-xs"><template #icon>
              <LuKey
                v-if="!p.configured && p.requires_api_key"
                class="h-3.5 w-3.5 shrink-0 text-warning"
                aria-hidden="true"
              />
            </template><span>{{ p.name }}</span><span v-if="!p.configured" class="text-[11px] font-medium ml-1 opacity-80">
              {{
                p.requires_api_key
                  ? t('tool.modals.autoScrape.goConfigure')
                  : t('tool.modals.autoScrape.goEnable')
              }}
            </span></Button>
        </div>
      </div>
    </div><DialogFooter><Button variant="outline" :disabled="entries.length === 0 || !hasAnyFieldSelected" @click="handleOpenDryRun"><component :is="LuSearchCheck" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.modals.autoScrape.dryRunFirst') }}</Button><div class="flex items-center gap-2">
        <Button variant="ghost" @click="emit('close')">{{ t('tool.common.cancel') }}</Button><Button :disabled="entries.length === 0 || !hasAnyFieldSelected" @click="handleStart"><component :is="LuSparkles" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.modals.autoScrape.startScrape', { count: entries.length }) }}</Button>
      </div></DialogFooter></DialogContent></Dialog></template>
