<script setup lang="ts">
import {
  Button,
} from '@/components/ui'
import { useI18n } from 'vue-i18n'
import { LuCheck, LuImage, LuLayers, LuZap } from 'vue-icons-plus/lu'
import { resolveScraperCoverUrl } from '../../api'
import type { ScrapeCandidate } from '../../types'

defineProps<{
  candidate: ScrapeCandidate
  selected: boolean
  loadingDetail: boolean
  isRepresentative: boolean
  providerCandidateCount: number
  coverUsable: boolean
}>()

const emit = defineEmits<{
  'select-preview': [candidate: ScrapeCandidate]
  'use-for-merge': [candidate: ScrapeCandidate]
  'direct-apply': [candidate: ScrapeCandidate]
  'mark-cover-broken': [url: string | null | undefined]
}>()

const { t } = useI18n()
</script>

<template><!-- Non-Interactive Card Container + Sibling Preview Trigger & Action Buttons --><div
    class="rounded-lg p-2.5 transition"
    :class="selected ? 'bg-primary/35 ring-1 ring-primary' : 'bg-background hover:bg-muted/55'"
  >
    <button
      type="button"
      class="flex w-full cursor-pointer items-start gap-2.5 rounded-md p-1 text-left outline-none focus-visible:outline-2 focus-visible:outline-secondary"
      @click="emit('select-preview', candidate)"
    >
      <div
        class="relative h-14 w-10 shrink-0 overflow-hidden rounded-sm bg-muted"
      >
        <img
          v-if="coverUsable"
          :src="resolveScraperCoverUrl(candidate.cover_url)"
          alt=""
          loading="lazy"
          referrerpolicy="no-referrer"
          class="h-full w-full object-cover"
          @error="emit('mark-cover-broken', candidate.cover_url)"
        /><div
          v-else
          class="flex h-full w-full flex-col items-center justify-center gap-0.5 text-muted-foreground/75"
        >
          <LuImage class="h-3.5 w-3.5" aria-hidden="true" /><span class="text-[11px] font-medium">{{ t('tool.workbench.merged.noImage') }}</span>
        </div>
      </div><div class="min-w-0 flex-1">
        <div class="flex items-start justify-between gap-1.5">
          <span class="text-sm font-medium line-clamp-2 text-foreground">
            {{ candidate.title }}
          </span><span
            class="text-[11px] font-medium shrink-0 rounded-full px-2 py-0.5"
            :class="selected ? 'bg-primary text-primary-foreground' : 'bg-muted text-muted-foreground'"
          >
            {{ candidate.provider_name }}
          </span>
        </div><div class="text-xs mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-muted-foreground">
          <span v-if="candidate.subtitle" class="truncate">{{ candidate.subtitle }}</span><span v-if="candidate.year != null" class="font-mono">{{ candidate.year }}</span>
        </div>
      </div>
    </button><div class="mt-1.5 flex flex-wrap items-center gap-1.5 pl-12">
      <Button variant="secondary" v-if="!isRepresentative" :disabled="loadingDetail" @click="emit('use-for-merge', candidate)"><component :is="LuLayers" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.workbench.merged.useForMerge') }}</Button><span
        v-else-if="providerCandidateCount > 1"
        class="text-[11px] font-medium inline-flex items-center gap-0.5 rounded-full bg-primary px-2 py-1 text-primary-foreground"
      >
        <LuCheck class="h-3 w-3" aria-hidden="true" /><span>{{ t('tool.workbench.merged.merging') }}</span>
      </span><Button variant="outline" :disabled="loadingDetail" @click="emit('direct-apply', candidate)"><component :is="LuZap" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.workbench.merged.directWrite') }}</Button>
    </div>
  </div></template>
