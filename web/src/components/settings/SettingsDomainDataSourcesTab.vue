<script setup lang="ts">
import { computed, defineAsyncComponent } from 'vue'
import { getDomainPlugin } from '@/sources'
import { useAppClientStore } from '@/stores/appServers'
import type { MediaKind } from '@/types/api'

const RepositoriesView = defineAsyncComponent(() => import('@/views/RepositoriesView.vue'))

const props = defineProps<{
  domain: MediaKind
}>()

const appClientStore = useAppClientStore()

const repositoryProtocol = computed(
  () => getDomainPlugin(props.domain).onlineSources.repositoryProtocol,
)
</script>

<template><div
    v-if="appClientStore.isStandaloneApp && repositoryProtocol"
    id="repositories-section"
    class="scroll-mt-20"
  >
    <RepositoriesView :embedded-protocol="repositoryProtocol" :domain="domain" />
  </div></template>
