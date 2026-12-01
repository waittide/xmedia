<script setup lang="ts">
import { computed, defineAsyncComponent } from 'vue'
import { getDomainPlugin } from '@/sources'
import { useAppClientStore } from '@/stores/appServers'
import type { MediaKind } from '@/types/api'

const RemoteSourcesView = defineAsyncComponent(() => import('@/views/RemoteSourcesView.vue'))

const props = defineProps<{
  domain: MediaKind
}>()

const appClientStore = useAppClientStore()

const remoteProtocol = computed(
  () => getDomainPlugin(props.domain).onlineSources.remoteProtocol,
)
</script>

<template>
  <div
    v-if="appClientStore.isStandaloneApp && remoteProtocol"
    id="remote-servers"
    class="scroll-mt-20"
  >
    <RemoteSourcesView :embedded-protocol="remoteProtocol" :domain="domain" />
  </div>
</template>
