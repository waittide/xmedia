<script setup lang="ts">
import {
  Button,
} from '@/components/ui'
import { useI18n } from 'vue-i18n'
import {
  LuArrowDown,
  LuArrowUp,
  LuBan,
  LuImage,
  LuLayers,
  LuSlidersHorizontal,
  LuZap,
} from 'vue-icons-plus/lu'
import { resolveScraperCoverUrl } from '../../api'
import type { ProviderBriefDto, ScrapeCandidate, ScrapedMetadata } from '../../types'
import { countPopulatedFields } from './candidateMetaHelpers'

defineProps<{
  mergedMeta: ScrapedMetadata | null
  selected: boolean
  waterfallExpanded: boolean
  orderedActiveBriefs: ProviderBriefDto[]
  ignoredProviderIds: Set<string>
  selectedByProvider: Record<string, ScrapeCandidate>
  detailsByProvider: Record<string, ScrapedMetadata>
  providerCandidateCounts: Record<string, number>
  activeSourceFilter: string
  brokenCoverUrls: Set<string>
}>()

const emit = defineEmits<{
  'select-merged': []
  'toggle-waterfall': []
  'direct-apply': [meta: ScrapedMetadata]
  'clear-ignored': []
  'toggle-ignored': [providerId: string]
  'move-order': [idx: number, delta: -1 | 1]
  'filter-source': [providerId: string]
  'mark-cover-broken': [url: string | null | undefined]
}>()

const { t } = useI18n()

function isCoverUsable(url: string | null | undefined, broken: Set<string>): boolean {
  const trimmed = url?.trim()
  return Boolean(trimmed && !broken.has(trimmed))
}
</script>

<template><!-- All-Muted Fallback Banner --><div
    v-if="!mergedMeta && ignoredProviderIds.size > 0"
    class="text-xs flex items-center justify-between gap-2 rounded-lg bg-warning/15 px-3 py-2 text-warning"
  >
    <span>{{ t('tool.workbench.merged.allMutedBanner', { count: ignoredProviderIds.size }) }}</span><Button variant="ghost" @click="emit('clear-ignored')">{{ t('tool.workbench.merged.restoreAll') }}</Button>
  </div><!-- Multi-source Merged Quick Card (Non-Interactive Container + Sibling Preview Trigger & Action Controls) --><div
    v-if="mergedMeta"
    class="rounded-lg p-2.5 transition"
    :class="selected ? 'bg-primary/50 ring-1 ring-primary' : 'bg-primary/25 hover:bg-primary/35'"
  >
    <button
      type="button"
      class="block w-full cursor-pointer rounded-md p-1 text-left outline-none focus-visible:outline-2 focus-visible:outline-secondary"
      @click="emit('select-merged')"
    >
      <div class="flex items-center justify-between gap-2">
        <div class="text-xs font-medium flex items-center gap-1.5 text-primary">
          <LuLayers class="h-3.5 w-3.5" aria-hidden="true" /><span>{{ t('tool.workbench.merged.title') }}</span><span
            class="text-[11px] font-medium rounded-full bg-background/85 px-1.5 py-0.5 text-muted-foreground"
          >
            {{ t('tool.workbench.merged.fieldsCount', { count: countPopulatedFields(mergedMeta) }) }}
          </span>
        </div><span
          v-if="selected"
          class="text-[11px] font-medium rounded-full bg-primary px-1.5 py-0.5 text-primary-foreground"
        >
          {{ t('tool.workbench.merged.previewing') }}
        </span>
      </div><div class="mt-2 flex items-start gap-2.5">
        <div
          class="relative h-14 w-10 shrink-0 overflow-hidden rounded-sm bg-background"
        >
          <img
            v-if="isCoverUsable(mergedMeta.cover_url, brokenCoverUrls)"
            :src="resolveScraperCoverUrl(mergedMeta.cover_url)"
            alt=""
            loading="lazy"
            referrerpolicy="no-referrer"
            class="h-full w-full object-cover"
            @error="emit('mark-cover-broken', mergedMeta.cover_url)"
          /><div
            v-else
            class="flex h-full w-full flex-col items-center justify-center gap-0.5 text-muted-foreground/75"
          >
            <LuImage class="h-3.5 w-3.5" aria-hidden="true" /><span class="text-[11px] font-medium">{{ t('tool.workbench.merged.noImage') }}</span>
          </div>
        </div><div class="min-w-0 flex-1">
          <div class="text-sm font-medium line-clamp-2 text-foreground">
            {{ mergedMeta.title || '—' }}
          </div><div class="text-xs mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-muted-foreground">
            <span v-if="mergedMeta.creators.length > 0" class="truncate">
              {{ mergedMeta.creators.join(' / ') }}
            </span><span v-if="mergedMeta.publisher_or_studio" class="truncate opacity-80">
              {{ mergedMeta.publisher_or_studio }}
            </span><span v-if="mergedMeta.published_date || mergedMeta.year != null" class="font-mono">
              {{ mergedMeta.published_date || mergedMeta.year }}
            </span>
          </div>
        </div>
      </div>
    </button><!-- Sibling Action Row --><div class="mt-1.5 flex flex-wrap items-center gap-1.5 pl-12">
      <Button :variant="((v) => v === 'tonal' ? 'secondary' : v === 'outlined' ? 'outline' : v === 'text' ? 'ghost' : 'default')(waterfallExpanded || ignoredProviderIds.size > 0 ? 'tonal' : 'outlined')" @click="emit('toggle-waterfall')"><component :is="LuSlidersHorizontal" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.workbench.merged.tuneSources') }}{{ ignoredProviderIds.size > 0 ? ` (-${ignoredProviderIds.size})` : '' }}</Button><Button @click="emit('direct-apply', mergedMeta)"><component :is="LuZap" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.workbench.merged.directWrite') }}</Button>
    </div><!-- Interactive Multi-Source Waterfall Priority & Mute Drawer --><div
      v-if="waterfallExpanded"
      class="mt-2.5 space-y-1.5 pt-2"
    >
      <div class="text-[11px] font-medium flex items-center justify-between text-muted-foreground">
        <span>{{ t('tool.workbench.merged.waterfallHint') }}</span><Button variant="ghost" v-if="ignoredProviderIds.size > 0" @click="emit('clear-ignored')">{{ t('tool.workbench.merged.restoreAll') }}</Button>
      </div><div class="space-y-1">
        <div
          v-for="(brief, idx) in orderedActiveBriefs"
          :key="brief.id"
          class="text-xs font-medium flex items-center justify-between gap-1.5 rounded-md px-2.5 py-1.5 transition"
          :class="ignoredProviderIds.has(brief.id) ? 'bg-card opacity-55' : 'bg-background'"
        >
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-1">
              <span class="text-[11px] font-medium font-mono text-primary">
                #{{ idx + 1 }}
              </span><span
                class="text-foreground"
                :class="ignoredProviderIds.has(brief.id) ? 'line-through' : ''"
              >
                {{ brief.name }}
              </span>
            </div><div class="text-[11px] font-medium truncate text-muted-foreground">
              {{
                selectedByProvider[brief.id]?.title ||
                detailsByProvider[brief.id]?.title ||
                t('tool.workbench.merged.unmatched')
              }}
            </div>
          </div><div class="flex shrink-0 items-center gap-0.5">
            <Button variant="ghost" v-if="(providerCandidateCounts[brief.id] ?? 0) > 1" @click="emit('filter-source', activeSourceFilter === brief.id ? 'all' : brief.id)">{{ t('tool.workbench.merged.switchCandidate', { count: providerCandidateCounts[brief.id] }) }}</Button><Button variant="ghost" size="icon-sm" :title="
                ignoredProviderIds.has(brief.id)
                  ? t('tool.workbench.merged.restoreSource')
                  : t('tool.workbench.merged.muteSource')
              " :aria-label="
                ignoredProviderIds.has(brief.id)
                  ? t('tool.workbench.merged.restoreSource')
                  : t('tool.workbench.merged.muteSource')
              " @click="emit('toggle-ignored', brief.id)" :class="(ignoredProviderIds.has(brief.id)) ? 'bg-accent text-accent-foreground' : ''"><component :is="LuBan" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="t('tool.workbench.merged.moveUp')" :disabled="idx === 0" :aria-label="t('tool.workbench.merged.moveUp')" @click="emit('move-order', idx, -1)"><component :is="LuArrowUp" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="t('tool.workbench.merged.moveDown')" :disabled="idx === orderedActiveBriefs.length - 1" :aria-label="t('tool.workbench.merged.moveDown')" @click="emit('move-order', idx, 1)"><component :is="LuArrowDown" class="size-4" aria-hidden="true" /></Button>
          </div>
        </div>
      </div>
    </div>
  </div></template>
