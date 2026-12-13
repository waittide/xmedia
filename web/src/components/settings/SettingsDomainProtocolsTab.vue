<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuCheck, LuCopy, LuEye, LuEyeOff, LuKeyRound, LuRadio } from 'vue-icons-plus/lu'
import {
  Button,
  EmptyState,
} from '@/components/ui'
import { useAuthStore } from '@/stores/auth'
import type { MediaKind } from '@/types/api'
import { useCopyFeedback } from './clipboard'
import { DOMAIN_ICONS } from './sections'

interface ProtocolEndpointRow {
  key: string
  domain: MediaKind
  label: string
  url: string
}

const props = withDefaults(
  defineProps<{
    domain?: MediaKind
  }>(),
  {
    domain: undefined,
  },
)

const { t } = useI18n()
const authStore = useAuthStore()
const { copiedKey, copyText } = useCopyFeedback()

const originUrl = computed(() => window.location.origin)
const showApiKey = ref(false)
const userApiKey = computed(() => authStore.user?.api_key?.trim() || '')
const maskedApiKey = computed(() => {
  const key = userApiKey.value
  if (!key) return ''
  if (showApiKey.value) return key
  if (key.length <= 10) return '••••••••'
  return `${key.slice(0, 6)}••••••••${key.slice(-4)}`
})

function includeDomain(kind: MediaKind): boolean {
  if (props.domain) return props.domain === kind && authStore.hasModule(kind)
  return authStore.hasModule(kind)
}

const protocolEndpoints = computed<ProtocolEndpointRow[]>(() => {
  const rows: ProtocolEndpointRow[] = []
  if (includeDomain('book')) {
    rows.push(
      {
        key: 'book12',
        domain: 'book',
        label: t('settings.bookOpds12Url'),
        url: `${originUrl.value}/opds/book/v1.2`,
      },
      {
        key: 'book20',
        domain: 'book',
        label: t('settings.bookOpds20Url'),
        url: `${originUrl.value}/opds/book/v2`,
      },
    )
  }
  if (includeDomain('comic')) {
    rows.push({
      key: 'comicPse',
      domain: 'comic',
      label: t('settings.comicOpdsPseUrl'),
      url: `${originUrl.value}/opds/comic/v1.2`,
    })
  }
  if (includeDomain('music')) {
    rows.push(
      {
        key: 'subServer',
        domain: 'music',
        label: t('settings.subsonicServerUrl'),
        url: originUrl.value,
      },
      {
        key: 'subRest',
        domain: 'music',
        label: t('settings.subsonicEndpointUrl'),
        url: `${originUrl.value}/rest`,
      },
    )
  }
  if (includeDomain('video')) {
    rows.push({
      key: 'videoJellyfin',
      domain: 'video',
      label: t('settings.videoJellyfinUrl'),
      url: `${originUrl.value}/jellyfin`,
    })
  }
  return rows
})
</script>

<template><section
    v-if="protocolEndpoints.length > 0"
    id="protocols"
    class="scroll-mt-20 space-y-2"
  >
    <div class="flex items-center justify-between gap-2 px-1">
      <div class="flex items-center gap-1.5">
        <LuRadio class="h-4 w-4 text-primary" aria-hidden="true" /><h2 class="text-xs font-medium text-primary">
          {{ t('settings.protocolsGuideTitle') }}
        </h2>
      </div><span class="text-[11px] font-medium rounded-full bg-success/15 px-2.5 py-0.5 font-medium text-success">
        {{ t('settings.protocolActive') }}
      </span>
    </div><div class="overflow-hidden rounded-lg bg-card">
      <div
        v-if="userApiKey"
        class="flex min-h-12 items-center justify-between gap-2.5 py-2 border-b border-border/25 bg-muted/60 px-4 sm:px-5"
      >
        <div class="grid min-w-0 flex-1 grid-cols-[auto_minmax(0,1fr)] items-center gap-x-2 gap-y-1 wrap-anywhere">
          <LuKeyRound class="h-4 w-4 shrink-0 text-primary" aria-hidden="true" /><span class="text-sm text-foreground">{{ t('settings.apiKeyTitle') }}</span><code
            class="col-span-full font-mono text-[11px] font-medium text-primary"
            :title="showApiKey ? userApiKey : undefined"
          >
            {{ maskedApiKey }}
          </code>
        </div><div class="flex shrink-0 items-center gap-0.5">
          <Button variant="ghost" size="icon-sm" :title="showApiKey ? t('settings.hideApiKey') : t('settings.showApiKey')" :aria-label="showApiKey ? t('settings.hideApiKey') : t('settings.showApiKey')" @click="showApiKey = !showApiKey" :class="(showApiKey) ? 'bg-accent text-accent-foreground' : ''"><component :is="showApiKey ? LuEyeOff : LuEye" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="copiedKey === 'protocolApiKey' ? t('common.copied') : t('common.copy')" :aria-label="copiedKey === 'protocolApiKey' ? t('common.copied') : t('common.copy')" @click="copyText('protocolApiKey', userApiKey)"><component :is="copiedKey === 'protocolApiKey' ? LuCheck : LuCopy" class="size-4" aria-hidden="true" /></Button>
        </div>
      </div><ul class="divide-y divide-border/25">
        <li
          v-for="ep in protocolEndpoints"
          :key="ep.key"
          class="flex min-h-12 items-center justify-between gap-2.5 py-2 px-4 sm:px-5"
        >
          <div class="grid min-w-0 flex-1 grid-cols-[auto_minmax(0,1fr)] items-center gap-x-2 gap-y-1 wrap-anywhere">
            <component
              :is="DOMAIN_ICONS[ep.domain]"
              class="h-4 w-4 shrink-0 text-primary"
              aria-hidden="true"
            /><span class="text-sm text-foreground">{{ ep.label }}</span><span
              class="col-span-full font-mono text-[11px] font-medium text-muted-foreground"
              :title="ep.url"
            >
              {{ ep.url }}
            </span>
          </div><Button variant="ghost" size="icon-sm" :title="copiedKey === ep.key ? t('common.copied') : t('common.copy')" :aria-label="copiedKey === ep.key ? t('common.copied') : t('common.copy')" @click="copyText(ep.key, ep.url)"><component :is="copiedKey === ep.key ? LuCheck : LuCopy" class="size-4" aria-hidden="true" /></Button>
        </li>
      </ul>
    </div>
  </section><section
    v-else
    id="protocols"
    class="scroll-mt-20 overflow-hidden rounded-lg bg-card"
  >
    <EmptyState
      compact
      :icon="LuRadio"
      :title="t('settings.domainProtocolEmptyTitle')"
      :description="t('settings.domainProtocolEmptyHint')"
    />
  </section></template>
