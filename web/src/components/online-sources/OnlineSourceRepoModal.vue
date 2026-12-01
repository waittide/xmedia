<script setup lang="ts" generic="S extends OnlineSourceSummaryDto">
import { useI18n } from 'vue-i18n'
import { LuStore } from 'vue-icons-plus/lu'
import MdDialog from '@/components/ui/MdDialog.vue'
import OnlineSourceStorePanel from './OnlineSourceStorePanel.vue'
import type { OnlineSourceManagerAdapter, OnlineSourceSummaryDto } from './types'

defineProps<{
  open: boolean
  domainLabel: string
  adapter: OnlineSourceManagerAdapter<S>
}>()

const emit = defineEmits<{
  close: []
  installed: []
}>()

const { t } = useI18n()
</script>

<template>
  <MdDialog :open="open" size="lg" @close="emit('close')">
    <template #header>
      <div class="flex min-w-0 flex-1 items-start gap-3">
        <div
          class="flex h-10 w-10 shrink-0 items-center justify-center rounded-corner-full bg-primary-container text-on-primary-container"
        >
          <LuStore class="h-5 w-5" aria-hidden="true" />
        </div>
        <div class="min-w-0 flex-1">
          <h2 class="text-title-large truncate text-on-surface">
            {{ t('onlineSources.market.title') }}
          </h2>
          <p class="text-body-small mt-0.5 text-on-surface-variant">
            {{ t('onlineSources.market.subtitle') }}
          </p>
        </div>
      </div>
    </template>

    <OnlineSourceStorePanel
      :domain-label="domainLabel"
      :adapter="adapter"
      :active="open"
      compact-list
      show-repo-editor
      @installed="emit('installed')"
    />

    <template #footer>
      <div class="flex w-full items-center justify-end">
        <button type="button" class="md-btn md-btn-tonal md-state" @click="emit('close')">
          {{ t('onlineSources.login.doneBtn') }}
        </button>
      </div>
    </template>
  </MdDialog>
</template>
