<script setup lang="ts">
import { computed, toRef } from 'vue'
import { useI18n } from 'vue-i18n'
import OnlineSourceEditShell from '@/components/online-sources/OnlineSourceEditShell.vue'
import { useOnlineSourceEdit } from '@/components/online-sources/useOnlineSourceEdit'
import { videoSourceAdapter, type VideoSourceSummaryDto } from '../onlineApi'

const props = defineProps<{
  open: boolean
  source: VideoSourceSummaryDto | null
}>()

const emit = defineEmits<{
  close: []
  saved: [source: VideoSourceSummaryDto]
  savedAndDebug: [source: VideoSourceSummaryDto]
}>()

const { t } = useI18n()
const domainLabel = computed(() => t('onlineSources.domainLabel.video'))
const title = computed(() =>
  t('onlineSources.edit.title', {
    domain: domainLabel.value,
    name: props.source?.name ?? '',
  }),
)

const {
  loading,
  saving,
  loadError,
  codeText,
  groupName,
  weight,
  enabled,
  codeValidation,
  copyCode,
  saveSource,
} = useOnlineSourceEdit<VideoSourceSummaryDto>({
  open: toRef(props, 'open'),
  source: toRef(props, 'source'),
  adapter: videoSourceAdapter,
  onSaved: (updated) => emit('saved', updated),
  onSavedAndDebug: (updated) => emit('savedAndDebug', updated),
  onClose: () => emit('close'),
})
</script>

<template>
  <OnlineSourceEditShell
    :open="open"
    :title="title"
    :subtitle="source?.source_url"
    :domain-label="domainLabel"
    :loading="loading"
    :saving="saving"
    :load-error="loadError"
    :code-text="codeText"
    :group-name="groupName"
    :weight="weight"
    :enabled="enabled"
    :code-validation="codeValidation"
    @close="emit('close')"
    @update:code-text="codeText = $event"
    @update:group-name="groupName = $event"
    @update:weight="weight = $event"
    @update:enabled="enabled = $event"
    @copy-code="copyCode"
    @save="saveSource"
  />
</template>
