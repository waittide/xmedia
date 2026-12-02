<script setup lang="ts">
import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FormField,
  SimpleSelect,
  Switch,
} from '@/components/ui'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuExternalLink,
  LuKey,
  LuRotateCcw,
  LuSave,
  LuSettings,
  LuShieldAlert,
} from 'vue-icons-plus/lu'
import { toolApi } from '../../api'
import { ADULT_PROVIDER_IDS } from '../../providers'
import type {
  ProviderConfigOverrideDto,
  ProviderStatusDto,
  PublicSettingsDto,
  UpdateToolSettingsInput,
} from '../../types'

const props = defineProps<{
  open: boolean
  provider: ProviderStatusDto | null
  settings: PublicSettingsDto | null
}>()

const emit = defineEmits<{
  close: []
  updated: [settings: PublicSettingsDto]
}>()

const { t } = useI18n()

const localeOptions = computed(() => [
  { value: '', label: t('tool.settings.providerDialog.inheritLocale') },
  { value: 'zh-CN', label: '简体中文 (zh-CN)' },
  { value: 'zh-TW', label: '繁體中文 (zh-TW)' },
  { value: 'ja-JP', label: '日本語 (ja-JP)' },
  { value: 'en-US', label: 'English (en-US)' },
])

const enabled = ref(true)
const httpProxy = ref('')
const locale = ref('')
const timeoutSecs = ref<string>('')
const userAgent = ref('')
const secretInput = ref('')
const saving = ref(false)
const clearingSecret = ref(false)
const errorMsg = ref<string | null>(null)

const providerId = computed(() => props.provider?.id ?? '')
const isAdultProvider = computed(() => ADULT_PROVIDER_IDS.has(providerId.value))

const secretSpec = computed<{
  label: string
  placeholder: string
  hasSecret: boolean
  masked: string | null
  field: 'tmdb_api_key' | 'bangumi_access_token' | 'qishui_cookie'
} | null>(() => {
  if (providerId.value === 'tmdb') {
    return {
      label: t('tool.settings.providerDialog.tmdbLabel'),
      placeholder: t('tool.settings.providerDialog.tmdbPlaceholder'),
      hasSecret: Boolean(props.settings?.has_tmdb_api_key),
      masked: props.settings?.tmdb_api_key_masked ?? null,
      field: 'tmdb_api_key',
    }
  }
  if (providerId.value === 'bangumi') {
    return {
      label: t('tool.settings.providerDialog.bangumiLabel'),
      placeholder: t('tool.settings.providerDialog.bangumiPlaceholder'),
      hasSecret: Boolean(props.settings?.has_bangumi_token),
      masked: props.settings?.bangumi_token_masked ?? null,
      field: 'bangumi_access_token',
    }
  }
  if (providerId.value === 'qishui') {
    return {
      label: t('tool.settings.providerDialog.qishuiLabel'),
      placeholder: t('tool.settings.providerDialog.qishuiPlaceholder'),
      hasSecret: Boolean(props.settings?.has_qishui_cookie),
      masked: props.settings?.qishui_cookie_masked ?? null,
      field: 'qishui_cookie',
    }
  }
  return null
})

const hasCustomOverrides = computed(() =>
  Boolean(
    httpProxy.value.trim() ||
      locale.value.trim() ||
      timeoutSecs.value.trim() ||
      userAgent.value.trim(),
  ),
)

watch(
  [() => props.open, () => props.provider?.id, () => props.settings === null],
  ([isOpen, id]) => {
    if (!isOpen || !id) return
    errorMsg.value = null
    secretInput.value = ''
    const cfg: ProviderConfigOverrideDto | undefined = props.settings?.provider_configs?.[id]
    enabled.value = props.provider?.enabled ?? cfg?.enabled ?? !isAdultProvider.value
    httpProxy.value = cfg?.http_proxy ?? ''
    locale.value = cfg?.locale ?? ''
    timeoutSecs.value = cfg?.timeout_secs ? String(cfg.timeout_secs) : ''
    userAgent.value = cfg?.user_agent ?? ''
  },
  { immediate: true },
)

function resetNetworkOverrides(): void {
  httpProxy.value = ''
  locale.value = ''
  timeoutSecs.value = ''
  userAgent.value = ''
}

async function handleClearSecret(): Promise<void> {
  if (!secretSpec.value || clearingSecret.value) return
  clearingSecret.value = true
  errorMsg.value = null
  try {
    const payload: UpdateToolSettingsInput = { [secretSpec.value.field]: '' }
    const next = await toolApi.updateSettings(payload)
    emit('updated', next)
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    clearingSecret.value = false
  }
}

async function handleSave(): Promise<void> {
  if (!providerId.value || saving.value) return
  saving.value = true
  errorMsg.value = null
  try {
    const parsedTimeout = timeoutSecs.value.trim()
      ? Math.max(5, Math.min(120, Math.round(Number(timeoutSecs.value))))
      : null
    const override: ProviderConfigOverrideDto = {
      enabled: enabled.value,
      http_proxy: httpProxy.value.trim() || null,
      locale: locale.value.trim() || null,
      timeout_secs: parsedTimeout && Number.isFinite(parsedTimeout) ? parsedTimeout : null,
      user_agent: userAgent.value.trim() || null,
    }
    const payload: UpdateToolSettingsInput = {
      provider_configs: {
        [providerId.value]: override,
      },
    }
    if (secretSpec.value && secretInput.value.trim()) {
      payload[secretSpec.value.field] = secretInput.value.trim()
    }
    const next = await toolApi.updateSettings(payload)
    secretInput.value = ''
    emit('updated', next)
    emit('close')
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    saving.value = false
  }
}
</script>

<template><Dialog :open="open && Boolean(provider)" @update:open="(v: boolean) => { if (!v) { !saving && emit('close') } }"><DialogContent class="flex flex-col sm:max-w-lg"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuSettings class="h-5 w-5 text-primary" aria-hidden="true" /><span>{{ 
      provider
        ? t('tool.settings.providerDialog.titleWithProvider', { name: provider.name })
        : t('tool.settings.providerDialog.titleFallback')
     }}</span></DialogTitle><DialogDescription>{{ provider?.description }}</DialogDescription></div></DialogHeader><div v-if="provider" class="space-y-4 py-1">
      <div
        v-if="errorMsg"
        role="alert"
        class="text-xs rounded-lg bg-destructive/15 px-3.5 py-2.5 text-destructive"
      >
        {{ errorMsg }}
      </div><!-- Enable Switch + Website Link --><div
        class="flex items-center justify-between gap-3 rounded-lg bg-muted px-4 py-3"
      >
        <div class="min-w-0">
          <div class="text-sm font-medium text-foreground">
            {{ t('tool.settings.providerDialog.enableProvider') }}
          </div><a
            v-if="provider.website"
            :href="provider.website"
            target="_blank"
            rel="noopener noreferrer"
            class="text-xs mt-0.5 inline-flex items-center gap-1 text-primary hover:underline"
          >
            <span class="truncate">{{ provider.website }}</span><LuExternalLink class="h-3 w-3 shrink-0" aria-hidden="true" />
          </a>
        </div><Switch v-model="enabled" :aria-label="t('tool.settings.providerDialog.enableProvider')" />
      </div><!-- Adult / R18 Provider Advisory --><div
        v-if="isAdultProvider"
        class="text-xs flex items-start gap-2.5 rounded-lg bg-warning/15/75 px-3.5 py-3 text-warning"
      >
        <LuShieldAlert class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" /><p class="leading-relaxed">
          {{ t('tool.settings.providerDialog.adultAdvisory') }}
        </p>
      </div><!-- Provider-Specific Secret Credential --><div
        v-if="secretSpec"
        class="space-y-2.5 rounded-lg bg-muted p-4"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="text-sm font-medium flex items-center gap-1.5 text-foreground">
            <LuKey class="h-4 w-4 text-primary" aria-hidden="true" /><span>{{ secretSpec.label }}</span>
          </div><div v-if="secretSpec.hasSecret" class="flex items-center gap-2">
            <span
              class="text-[11px] font-medium rounded-full bg-success/15 px-2.5 py-0.5 font-mono text-success"
            >
              {{ t('tool.settings.providerDialog.configuredPrefix', { masked: secretSpec.masked ?? '' }) }}
            </span><Button variant="ghost" :disabled="clearingSecret" @click="handleClearSecret" class="text-destructive hover:text-destructive hover:bg-destructive/10">{{ t('tool.settings.providerDialog.clearSecret') }}</Button>
          </div>
        </div><FormField size="sm" v-model="secretInput" type="password" :aria-label="secretSpec.label" :placeholder="secretSpec.placeholder" />
      </div><!-- Independent Network & Locale Overrides --><div class="space-y-3 rounded-lg bg-muted p-4">
        <div class="flex items-center justify-between gap-2">
          <div>
            <div class="text-sm font-medium text-foreground">
              {{ t('tool.settings.providerDialog.overridesTitle') }}
            </div><p class="text-xs mt-0.5 text-muted-foreground">
              {{ t('tool.settings.providerDialog.overridesDesc') }}
            </p>
          </div><Button variant="ghost" v-if="hasCustomOverrides" @click="resetNetworkOverrides"><component :is="LuRotateCcw" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.settings.providerDialog.resetInherit') }}</Button>
        </div><div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div class="flex flex-col gap-1">
            <span class="text-xs font-medium text-muted-foreground">
              {{ t('tool.settings.providerDialog.overrideLocale') }}
            </span><SimpleSelect size="sm" v-model="locale" :options="localeOptions" />
          </div><FormField size="sm" v-model="timeoutSecs" type="number" min="5" max="120" :label="t('tool.settings.providerDialog.overrideTimeout')" :placeholder="t('tool.settings.providerDialog.timeoutPlaceholder')" />
        </div><FormField size="sm" v-model="httpProxy" :label="t('tool.settings.providerDialog.overrideProxy')" :placeholder="
            settings?.http_proxy
              ? t('tool.settings.providerDialog.inheritProxyPlaceholder', {
                  proxy: settings.http_proxy,
                })
              : t('tool.settings.providerDialog.proxyPlaceholder')
          " /><FormField size="sm" v-model="userAgent" :label="t('tool.settings.providerDialog.overrideUa')" :placeholder="t('tool.settings.providerDialog.uaPlaceholder')" />
      </div>
    </div><DialogFooter><div class="flex items-center justify-end gap-2">
        <Button variant="ghost" :disabled="saving" @click="emit('close')">{{ t('tool.common.cancel') }}</Button><Button :loading="saving" @click="handleSave"><component :is="LuSave" v-if="!(saving)" class="size-4 shrink-0" aria-hidden="true" />{{ saving ? t('tool.common.saving') : t('tool.settings.providerDialog.saveProvider') }}</Button>
      </div></DialogFooter></DialogContent></Dialog></template>
