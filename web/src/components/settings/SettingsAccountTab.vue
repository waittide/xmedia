<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { renderSVG } from 'uqr'
import {
  LuCheck,
  LuCopy,
  LuEye,
  LuEyeOff,
  LuQrCode,
  LuRotateCw,
  LuShieldCheck,
  LuUser,
} from 'vue-icons-plus/lu'
import { api } from '@/api/client'
import { MdButton, MdCard, MdIconButton, MdTextField } from '@/components/ui'
import { useAppClientStore } from '@/stores/appServers'
import { useAuthStore } from '@/stores/auth'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import type { PairTicketDto } from '@/types/api'
import { useCopyFeedback } from './clipboard'

const emit = defineEmits<{
  error: [message: string]
}>()

const { t } = useI18n()
const authStore = useAuthStore()
const appClientStore = useAppClientStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()
const { copiedKey, copyText } = useCopyFeedback()

const currentPwd = ref('')
const nextPwd = ref('')
const pwdSuccess = ref('')
const savingPwd = ref(false)
const rotatingKey = ref(false)
const showApiKey = ref(false)

const pairTicket = ref<PairTicketDto | null>(null)
const generatingPair = ref(false)
const pairRemainingSecs = ref(0)
const selectedPairBaseUrl = ref('')
let pairTimer: ReturnType<typeof setInterval> | null = null

function clearPairTimer(): void {
  if (pairTimer !== null) {
    clearInterval(pairTimer)
    pairTimer = null
  }
}

onBeforeUnmount(() => {
  clearPairTimer()
})

function isLoopbackOrigin(rawUrl: string): boolean {
  try {
    const host = new URL(rawUrl).hostname.replace(/^\[|\]$/g, '').toLowerCase()
    return host === 'localhost' || host === '127.0.0.1' || host === '::1'
  } catch {
    return false
  }
}

const pairBaseUrlOptions = computed<string[]>(() => {
  const candidates = pairTicket.value?.candidate_urls ?? []
  const out = [...candidates]
  if (typeof window !== 'undefined' && window.location.origin) {
    const currentOrigin = window.location.origin.replace(/\/+$/, '')
    if (!out.includes(currentOrigin)) {
      if (isLoopbackOrigin(currentOrigin) && out.length > 0) {
        out.push(currentOrigin)
      } else {
        out.unshift(currentOrigin)
      }
    }
  }
  return out
})

const effectivePairBaseUrl = computed<string>(() => {
  if (selectedPairBaseUrl.value && pairBaseUrlOptions.value.includes(selectedPairBaseUrl.value)) {
    return selectedPairBaseUrl.value
  }
  return pairBaseUrlOptions.value[0] ?? (typeof window !== 'undefined' ? window.location.origin : '')
})

const pairQrUrl = computed<string>(() => {
  if (!pairTicket.value || pairRemainingSecs.value <= 0 || !effectivePairBaseUrl.value) return ''
  try {
    const url = new URL('/login', `${effectivePairBaseUrl.value}/`)
    url.searchParams.set('pair', pairTicket.value.ticket)
    if (pairTicket.value.host_id) {
      url.searchParams.set('host', pairTicket.value.host_id)
    }
    const alts = pairBaseUrlOptions.value.filter(
      (u) => u !== effectivePairBaseUrl.value && !isLoopbackOrigin(u),
    )
    if (alts.length > 0) {
      url.searchParams.set('alts', alts.slice(0, 4).join(','))
    }
    return url.toString()
  } catch {
    return ''
  }
})

const pairQrSvgDataUrl = computed<string>(() => {
  if (!pairQrUrl.value) return ''
  try {
    const svg = renderSVG(pairQrUrl.value, { border: 2 })
    return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`
  } catch {
    return ''
  }
})

const formattedPairCountdown = computed<string>(() => {
  const secs = Math.max(0, pairRemainingSecs.value)
  const mm = String(Math.floor(secs / 60)).padStart(2, '0')
  const ss = String(secs % 60).padStart(2, '0')
  return `${mm}:${ss}`
})

async function handleGeneratePairTicket(): Promise<void> {
  if (generatingPair.value) return
  emit('error', '')
  generatingPair.value = true
  try {
    const issued = await api.createPairTicket()
    pairTicket.value = issued
    pairRemainingSecs.value = issued.expires_in_secs
    if (issued.host_id && issued.candidate_urls.length > 0) {
      appClientStore.registerHostCandidates(issued.host_id, issued.candidate_urls)
    }
    selectedPairBaseUrl.value = issued.candidate_urls[0] ?? ''
    clearPairTimer()
    pairTimer = setInterval(() => {
      if (pairRemainingSecs.value <= 1) {
        pairRemainingSecs.value = 0
        clearPairTimer()
      } else {
        pairRemainingSecs.value -= 1
      }
    }, 1000)
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err)
    emit('error', msg)
    snackbarStore.show({ message: msg, tone: 'error' })
  } finally {
    generatingPair.value = false
  }
}

const displayLabel = computed(
  () => authStore.user?.display_name || authStore.user?.username || '',
)

const avatarInitial = computed(() => {
  const raw = displayLabel.value.trim()
  return raw ? raw.charAt(0).toUpperCase() : '?'
})

async function submitPasswordChange(): Promise<void> {
  emit('error', '')
  pwdSuccess.value = ''
  if (nextPwd.value.length < 6) {
    emit('error', t('auth.passwordPlaceholder'))
    return
  }
  savingPwd.value = true
  try {
    const session = await api.changePassword({
      current_password: currentPwd.value,
      new_password: nextPwd.value,
    })
    authStore.setUser(session.user)
    currentPwd.value = ''
    nextPwd.value = ''
    pwdSuccess.value = t('auth.passwordUpdated')
    snackbarStore.show(t('auth.passwordUpdated'))
  } catch (err) {
    emit('error', err instanceof Error ? err.message : String(err))
  } finally {
    savingPwd.value = false
  }
}

async function handleRotateApiKey(): Promise<void> {
  const ok = await dialogStore.confirm({
    title: t('settings.rotateApiKey'),
    message: t('settings.rotateApiKeyConfirm'),
    confirmText: t('settings.rotateApiKeyBtn'),
    danger: true,
  })
  if (!ok) return
  emit('error', '')
  rotatingKey.value = true
  try {
    const updated = await api.rotateApiKey()
    authStore.setUser(updated)
    snackbarStore.show(t('settings.apiKeyRotated'))
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err)
    emit('error', msg)
    snackbarStore.show({ message: msg, tone: 'error' })
  } finally {
    rotatingKey.value = false
  }
}
</script>

<template>
  <!-- Profile Summary -->
  <MdCard v-if="authStore.user" as="section" variant="tonal" padding="lg">
    <div class="flex flex-wrap items-center justify-between gap-4">
      <div class="flex min-w-0 items-center gap-3.5">
        <div
          class="text-title-large flex h-12 w-12 shrink-0 items-center justify-center rounded-corner-full bg-primary-container text-on-primary-container"
          aria-hidden="true"
        >
          {{ avatarInitial }}
        </div>
        <div class="min-w-0">
          <div class="flex flex-wrap items-center gap-2">
            <h2 class="text-title-medium truncate text-on-surface">
              {{ displayLabel }}
            </h2>
            <span
              class="text-label-small inline-flex items-center gap-1 rounded-corner-full px-2.5 py-0.5"
              :class="
                authStore.isAdmin
                  ? 'bg-primary-container text-on-primary-container'
                  : 'bg-secondary-container text-on-secondary-container'
              "
            >
              <LuShieldCheck v-if="authStore.isAdmin" class="h-3 w-3" />
              <LuUser v-else class="h-3 w-3" />
              <span>{{ authStore.isAdmin ? t('auth.roleAdmin') : t('auth.roleMember') }}</span>
            </span>
          </div>
          <p class="text-body-small mt-0.5 truncate font-mono text-on-surface-variant">
            @{{ authStore.user.username }}
          </p>
        </div>
      </div>

      <span
        class="text-label-medium rounded-corner-full px-3 py-1"
        :class="
          authStore.user.is_active
            ? 'bg-success-container text-on-success-container'
            : 'bg-surface-container-high text-on-surface-variant'
        "
      >
        {{ authStore.user.is_active ? t('auth.activeAccount') : t('auth.disabledAccount') }}
      </span>
    </div>
  </MdCard>

  <!-- QR Device Pairing -->
  <MdCard
    v-if="!appClientStore.isStandaloneApp"
    as="section"
    variant="tonal"
    padding="lg"
    class="space-y-4"
  >
    <div class="flex flex-wrap items-start justify-between gap-3">
      <div class="min-w-0">
        <div class="flex items-center gap-2">
          <LuQrCode class="h-4 w-4 shrink-0 text-primary" aria-hidden="true" />
          <h2 class="text-title-medium text-on-surface">
            {{ t('settings.qrPairTitle') }}
          </h2>
        </div>
        <p class="text-body-small mt-1 text-on-surface-variant">
          {{ t('settings.qrPairDesc') }}
        </p>
      </div>

      <MdButton
        :variant="pairQrSvgDataUrl ? 'tonal' : 'filled'"
        :icon="pairQrSvgDataUrl ? LuRotateCw : LuQrCode"
        :loading="generatingPair"
        @click="handleGeneratePairTicket"
      >
        {{ pairQrSvgDataUrl ? t('common.refresh') : t('settings.qrPairGenerateBtn') }}
      </MdButton>
    </div>

    <div
      v-if="pairTicket && pairQrSvgDataUrl"
      class="flex flex-col items-center gap-4 rounded-corner-lg bg-surface-container p-4 sm:flex-row sm:items-start"
    >
      <img
        :src="pairQrSvgDataUrl"
        :alt="t('settings.qrPairTitle')"
        class="h-44 w-44 shrink-0 rounded-corner-md bg-white p-2 shadow-sm select-none"
      />

      <div class="min-w-0 flex-1 space-y-3 text-center sm:text-left">
        <div class="flex flex-wrap items-center justify-center gap-2 sm:justify-start">
          <span
            class="text-label-medium rounded-corner-full bg-primary-container px-3 py-1 tabular-nums text-on-primary-container"
          >
            {{ t('settings.qrPairExpiresIn', { time: formattedPairCountdown }) }}
          </span>
          <span class="text-label-small text-on-surface-variant">
            {{ t('settings.qrPairSingleUseBadge') }}
          </span>
        </div>

        <div v-if="pairBaseUrlOptions.length > 1" class="space-y-1.5">
          <p class="text-label-small text-on-surface-variant">
            {{ t('settings.qrPairRouteLabel') }}
          </p>
          <div class="flex flex-wrap justify-center gap-1.5 sm:justify-start">
            <button
              v-for="candidate in pairBaseUrlOptions"
              :key="candidate"
              type="button"
              class="md-state text-label-small cursor-pointer rounded-corner-full px-2.5 py-1 font-mono transition-colors"
              :class="
                candidate === effectivePairBaseUrl
                  ? 'bg-secondary-container text-on-secondary-container'
                  : 'bg-surface-container-high text-on-surface-variant hover:text-on-surface'
              "
              @click="selectedPairBaseUrl = candidate"
            >
              {{ candidate }}
            </button>
          </div>
        </div>

        <div class="flex flex-wrap items-center justify-center gap-2 sm:justify-start">
          <MdButton
            variant="tonal"
            size="sm"
            :icon="copiedKey === 'pairLink' ? LuCheck : LuCopy"
            @click="copyText('pairLink', pairQrUrl)"
          >
            {{ copiedKey === 'pairLink' ? t('common.copied') : t('settings.qrPairCopyLinkBtn') }}
          </MdButton>
        </div>
      </div>
    </div>

    <p
      v-else-if="pairTicket && pairRemainingSecs <= 0"
      class="text-body-small rounded-corner-md bg-surface-container px-3.5 py-2.5 text-on-surface-variant"
    >
      {{ t('settings.qrPairExpiredHint') }}
    </p>
  </MdCard>

  <!-- API Key -->
  <MdCard as="section" variant="tonal" padding="lg" class="space-y-4">
    <div>
      <h2 class="text-title-medium text-on-surface">
        {{ t('settings.apiKeyTitle') }}
      </h2>
      <p class="text-body-small mt-1 text-on-surface-variant">
        {{ t('settings.apiKeyDesc') }}
      </p>
    </div>

    <div class="flex flex-col gap-2.5 sm:flex-row sm:items-center">
      <div class="min-w-0 flex-1">
        <MdTextField
          :model-value="authStore.user?.api_key || ''"
          :type="showApiKey ? 'text' : 'password'"
          readonly
          size="sm"
          autocomplete="off"
          :aria-label="t('settings.apiKeyTitle')"
        >
          <template #trailing>
            <MdIconButton
              size="sm"
              :icon="showApiKey ? LuEyeOff : LuEye"
              :selected="showApiKey"
              :aria-label="showApiKey ? t('settings.hideApiKey') : t('settings.showApiKey')"
              @click="showApiKey = !showApiKey"
            />
          </template>
        </MdTextField>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <MdButton
          variant="tonal"
          :icon="copiedKey === 'apiKey' ? LuCheck : LuCopy"
          @click="copyText('apiKey', authStore.user?.api_key || '')"
        >
          {{ copiedKey === 'apiKey' ? t('common.copied') : t('common.copy') }}
        </MdButton>

        <MdButton
          variant="outlined"
          tone="error"
          :icon="LuRotateCw"
          :loading="rotatingKey"
          @click="handleRotateApiKey"
        >
          {{ t('settings.rotateApiKeyBtn') }}
        </MdButton>
      </div>
    </div>
  </MdCard>

  <!-- Change Password -->
  <MdCard as="section" variant="tonal" padding="lg" class="space-y-4">
    <div>
      <h2 class="text-title-medium text-on-surface">
        {{ t('settings.changePasswordTitle') }}
      </h2>
      <p class="text-body-small mt-1 text-on-surface-variant">
        {{ t('settings.changePasswordDesc') }}
      </p>
    </div>

    <div
      v-if="pwdSuccess"
      class="text-body-small rounded-corner-md bg-success-container px-3.5 py-2.5 text-on-success-container"
    >
      {{ pwdSuccess }}
    </div>

    <form class="max-w-md space-y-4" @submit.prevent="submitPasswordChange">
      <MdTextField
        v-model="currentPwd"
        type="password"
        required
        autocomplete="current-password"
        :label="t('auth.currentPassword')"
        :disabled="savingPwd"
      />

      <MdTextField
        v-model="nextPwd"
        type="password"
        required
        autocomplete="new-password"
        :label="t('auth.newPassword')"
        :placeholder="t('auth.passwordPlaceholder')"
        :disabled="savingPwd"
      />

      <MdButton type="submit" variant="filled" :loading="savingPwd">
        {{ t('common.save') }}
      </MdButton>
    </form>
  </MdCard>
</template>
