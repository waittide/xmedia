<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import OnlineSourceStorePanel from '@/components/online-sources/OnlineSourceStorePanel.vue'
import { clearOnlineBrowseSnapshot } from '@/composables/useBrowseSessionCache'
import { getDomainPlugin } from '@/sources'
import type { MediaKind } from '@/types/api'

const props = defineProps<{
  domain: MediaKind
}>()

const { t } = useI18n()

const domainLabel = computed(() => t(`onlineSources.domainLabel.${props.domain}`))
const activeAdapter = computed(() => getDomainPlugin(props.domain).onlineSources.getAdapter())

function handleInstalled(): void {
  clearOnlineBrowseSnapshot(props.domain)
}
</script>

<template>
  <OnlineSourceStorePanel
    :domain-label="domainLabel"
    :adapter="activeAdapter"
    :active="true"
    :show-repo-editor="true"
    @installed="handleInstalled"
  />
</template>
