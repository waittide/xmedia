<script setup lang="ts" generic="S extends OnlineSourceSummaryDto">
import { renderSVG } from 'uqr'
import { computed, onBeforeUnmount, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuCheckCircle2,
  LuCookie,
  LuCopy,
  LuExternalLink,
  LuKeyRound,
  LuLoader2,
  LuLogOut,
  LuQrCode,
  LuRefreshCw,
  LuShieldCheck,
  LuSlidersHorizontal,
  LuSmartphone,
  LuUserCheck,
} from 'vue-icons-plus/lu'
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogTitle,
  type SelectOption,
  SimpleSelect,
  Switch,
  TabBar,
  type TabItem,
} from '@/components/ui'
import { clearOnlineItemStateCache } from '@/sources'
import { useSnackbarStore } from '@/stores/snackbar'
import {
  extractApiError,
  flattenPluginSettingLeafFields,
  isContractAuthSupported,
  isSafeDataImageUrl,
  isSafeHttpUrl,
  notifyOnlineSourceAuthChanged,
  type OnlineSourceSummaryDto,
  type PluginAuthActionPayload,
  type PluginAuthActionResponseDto,
  type PluginProfileDto,
  type PluginSettingFieldDto,
} from './types'

type ContractAuthTab = 'qr' | 'otp' | 'password' | 'oauth' | 'cookie'

const props = defineProps<{
  open: boolean
  domainLabel: string
  source: S | null
  runPluginAuth?: (
    id: string,
    payload: PluginAuthActionPayload,
  ) => Promise<PluginAuthActionResponseDto<S>>
  updatePluginSettings?: (id: string, values: Record<string, unknown>) => Promise<S>
  buildProxyImageUrl?: (
    rawUrl: string | null | undefined,
    sourceId?: string | null,
    cacheBust?: string | number | null,
  ) => string
}>()

const emit = defineEmits<{
  close: []
  updated: [source: S]
}>()

const { t } = useI18n()
const snackbar = useSnackbarStore()

const activeAuthTab = ref<ContractAuthTab>('qr')
const authProfile = ref<PluginProfileDto | null>(null)
const loadingStatus = ref(false)
const loggingOut = ref(false)

const qrLoading = ref(false)
const qrKey = ref('')
const qrUrl = ref('')
const qrImage = ref('')
const qrStatus = ref<'idle' | 'waiting' | 'scanned' | 'confirmed' | 'expired' | 'failed'>('idle')
const qrMessage = ref('')
let qrPollTimer: ReturnType<typeof setInterval> | null = null
let qrPollInFlight = false

const otpCountryCode = ref('86')
const otpPhone = ref('')
const otpCode = ref('')
const otpSending = ref(false)
const otpVerifying = ref(false)
const otpCooldown = ref(0)
let otpCooldownTimer: ReturnType<typeof setInterval> | null = null

const pwdUsername = ref('')
const pwdPassword = ref('')
const pwdCaptchaId = ref('')
const pwdCaptchaImage = ref('')
const pwdCaptchaCode = ref('')
const pwdCaptchaLoading = ref(false)
const pwdSubmitting = ref(false)

const oauthStarting = ref(false)
const oauthExchanging = ref(false)
const oauthUrl = ref('')
const oauthState = ref('')
const oauthCallbackInput = ref('')

const cookieInput = ref('')
const cookieSubmitting = ref(false)

const settingsDraft = reactive<Record<string, unknown>>({})
const savingSettings = ref(false)

let sessionSeq = 0
let statusSeq = 0
let qrSeq = 0
let captchaSeq = 0
let actionSeq = 0

const hasContractAuth = computed(
  () => Boolean(props.runPluginAuth && isContractAuthSupported(props.source?.auth)),
)

const isLoggedIn = computed(() => Boolean(authProfile.value?.logged_in))

const settingsSchema = computed<PluginSettingFieldDto[]>(
  () => props.source?.settings_schema ?? [],
)

const visibleSettingsSchema = computed<PluginSettingFieldDto[]>(() => {
  const hideAuthFields = isLoggedIn.value
  const out: PluginSettingFieldDto[] = []
  for (const field of settingsSchema.value) {
    if (hideAuthFields && field.hide_when_logged_in) continue
    if (field.type === 'group') {
      const items = (field.items ?? []).filter(
        (sub) => !(hideAuthFields && sub.hide_when_logged_in),
      )
      if (items.length > 0) {
        out.push({ ...field, items })
      }
    } else {
      out.push(field)
    }
  }
  return out
})

const hasDeclarativeSettings = computed(
  () =>
    Boolean(
      props.updatePluginSettings &&
        flattenPluginSettingLeafFields(visibleSettingsSchema.value).length > 0,
    ),
)

const contractAuthTabs = computed<TabItem[]>(() => {
  const auth = props.source?.auth
  if (!auth) return []
  const items: TabItem[] = []
  if (auth.qr_code) {
    items.push({
      value: 'qr',
      label: t('onlineSources.login.tabQr'),
      icon: LuQrCode,
    })
  }
  if (auth.otp) {
    items.push({
      value: 'otp',
      label: t('onlineSources.login.tabOtp'),
      icon: LuSmartphone,
    })
  }
  if (auth.password) {
    items.push({
      value: 'password',
      label: t('onlineSources.login.tabPassword'),
      icon: LuKeyRound,
    })
  }
  if (auth.oauth) {
    items.push({
      value: 'oauth',
      label: t('onlineSources.login.tabOauth'),
      icon: LuShieldCheck,
    })
  }
  if (auth.cookie) {
    items.push({
      value: 'cookie',
      label: t('onlineSources.login.tabCookie'),
      icon: LuCookie,
    })
  }
  return items
})

const resolvedCaptchaImage = computed<string>(() => {
  const raw = pwdCaptchaImage.value.trim()
  if (!raw) return ''
  if (raw.toLowerCase().startsWith('data:')) {
    return isSafeDataImageUrl(raw) ? raw : ''
  }
  if (!isSafeHttpUrl(raw)) return ''
  if (props.buildProxyImageUrl) {
    return props.buildProxyImageUrl(raw, props.source?.id ?? null, pwdCaptchaId.value || Date.now())
  }
  return raw
})

const contractQrDataImage = computed<string>(() => {
  const raw = qrImage.value.trim()
  if (!raw) return ''
  if (raw.toLowerCase().startsWith('data:')) {
    return isSafeDataImageUrl(raw) ? raw : ''
  }
  if (!isSafeHttpUrl(raw)) return ''
  if (props.buildProxyImageUrl) {
    return props.buildProxyImageUrl(raw, props.source?.id ?? null, qrKey.value || null)
  }
  return raw
})

const contractQrSvg = computed<string>(() => {
  const raw = qrUrl.value.trim()
  if (!raw || contractQrDataImage.value) return ''
  try {
    return renderSVG(raw, {
      ecc: 'M',
      border: 2,
      whiteColor: '#FFFFFF',
      blackColor: '#111318',
    })
  } catch {
    return ''
  }
})

const resolvedProfileAvatar = computed<string>(() => {
  const raw = authProfile.value?.avatar_url?.trim() ?? ''
  if (!raw) return ''
  if (raw.toLowerCase().startsWith('data:')) {
    return isSafeDataImageUrl(raw) ? raw : ''
  }
  if (!isSafeHttpUrl(raw)) return ''
  if (props.buildProxyImageUrl) {
    return props.buildProxyImageUrl(raw, props.source?.id ?? null)
  }
  return raw
})

function stopQrPoll(): void {
  if (qrPollTimer !== null) {
    clearInterval(qrPollTimer)
    qrPollTimer = null
  }
  qrPollInFlight = false
}

function stopOtpCountdown(): void {
  if (otpCooldownTimer !== null) {
    clearInterval(otpCooldownTimer)
    otpCooldownTimer = null
  }
  otpCooldown.value = 0
}

onBeforeUnmount(() => {
  stopQrPoll()
  stopOtpCountdown()
})

function startOtpCountdown(seconds: number): void {
  stopOtpCountdown()
  const initial = Math.max(1, Math.min(300, Math.trunc(seconds || 60)))
  otpCooldown.value = initial
  otpCooldownTimer = setInterval(() => {
    if (otpCooldown.value <= 1) {
      stopOtpCountdown()
    } else {
      otpCooldown.value -= 1
    }
  }, 1000)
}

function emitAuthStateInvalidated(sourceId: string, scopes?: readonly string[] | null): void {
  clearOnlineItemStateCache()
  notifyOnlineSourceAuthChanged(sourceId, scopes)
}

function hydrateSettingsFromSource(src: S): void {
  for (const k of Object.keys(settingsDraft)) {
    delete settingsDraft[k]
  }
  const values = src.settings_values ?? {}
  for (const field of flattenPluginSettingLeafFields(src.settings_schema)) {
    const raw = values[field.key] !== undefined ? values[field.key] : field.default_value
    if (field.type === 'switch') {
      settingsDraft[field.key] = Boolean(raw)
    } else if (raw === null || raw === undefined) {
      settingsDraft[field.key] = ''
    } else {
      settingsDraft[field.key] = String(raw)
    }
  }
}

function resetEditorState(): void {
  sessionSeq += 1
  statusSeq += 1
  qrSeq += 1
  captchaSeq += 1
  actionSeq += 1
  stopQrPoll()
  stopOtpCountdown()

  for (const k of Object.keys(settingsDraft)) {
    delete settingsDraft[k]
  }

  authProfile.value = null
  loadingStatus.value = false
  loggingOut.value = false
  qrLoading.value = false
  qrKey.value = ''
  qrUrl.value = ''
  qrImage.value = ''
  qrStatus.value = 'idle'
  qrMessage.value = ''
  otpCountryCode.value = '86'
  otpPhone.value = ''
  otpCode.value = ''
  otpSending.value = false
  otpVerifying.value = false
  pwdUsername.value = ''
  pwdPassword.value = ''
  pwdCaptchaId.value = ''
  pwdCaptchaImage.value = ''
  pwdCaptchaCode.value = ''
  pwdCaptchaLoading.value = false
  pwdSubmitting.value = false
  oauthStarting.value = false
  oauthExchanging.value = false
  oauthUrl.value = ''
  oauthState.value = ''
  oauthCallbackInput.value = ''
  cookieInput.value = ''
  cookieSubmitting.value = false
  savingSettings.value = false
}

function startQrPollingLoop(sourceId: string): void {
  stopQrPoll()
  qrPollTimer = setInterval(() => {
    if (
      !props.open ||
      props.source?.id !== sourceId ||
      activeAuthTab.value !== 'qr' ||
      !qrKey.value ||
      (qrStatus.value !== 'waiting' && qrStatus.value !== 'scanned')
    ) {
      stopQrPoll()
      return
    }
    if (qrPollInFlight || !props.runPluginAuth) return
    qrPollInFlight = true
    const currentQrSeq = qrSeq
    const currentSession = sessionSeq
    const key = qrKey.value
    void props
      .runPluginAuth(sourceId, { action: 'qr_poll', key })
      .then((res) => {
        if (
          currentSession !== sessionSeq ||
          currentQrSeq !== qrSeq ||
          !props.open ||
          props.source?.id !== sourceId
        ) {
          return
        }
        const st = (res.status ?? '').toLowerCase()
        if (res.message) qrMessage.value = res.message
        if (st === 'scanned') {
          qrStatus.value = 'scanned'
        } else if (st === 'confirmed' || (res.ok && res.profile?.logged_in)) {
          qrStatus.value = 'confirmed'
          stopQrPoll()
          if (res.profile) authProfile.value = res.profile
          emit('updated', res.source)
          emitAuthStateInvalidated(sourceId, res.refreshed_scopes)
          snackbar.show({
            message: res.message || t('onlineSources.login.authSuccessToast'),
          })
        } else if (st === 'expired') {
          qrStatus.value = 'expired'
          stopQrPoll()
        } else if (st === 'failed') {
          qrStatus.value = 'failed'
          stopQrPoll()
        }
      })
      .catch(() => {
        // transient network hiccup during polling is ignored
      })
      .finally(() => {
        qrPollInFlight = false
      })
  }, 2000)
}

async function startQrLogin(): Promise<void> {
  const src = props.source
  if (!src || !props.runPluginAuth || !src.auth?.qr_code || qrLoading.value) return
  stopQrPoll()
  const sourceId = src.id
  const currentSession = sessionSeq
  const seq = ++qrSeq
  qrLoading.value = true
  qrMessage.value = ''
  try {
    const res = await props.runPluginAuth(sourceId, { action: 'qr_create' })
    if (
      currentSession !== sessionSeq ||
      seq !== qrSeq ||
      !props.open ||
      props.source?.id !== sourceId
    ) {
      return
    }
    qrKey.value = res.qr_key ?? ''
    qrUrl.value = res.qr_url ?? ''
    qrImage.value = res.qr_image ?? ''
    qrMessage.value = res.message ?? ''
    if (res.ok && (qrUrl.value || qrImage.value)) {
      qrStatus.value = 'waiting'
      if (qrKey.value && activeAuthTab.value === 'qr') {
        startQrPollingLoop(sourceId)
      }
    } else {
      qrStatus.value = 'failed'
      if (res.message) {
        snackbar.show({ message: res.message, tone: 'error' })
      }
    }
  } catch (err) {
    if (
      currentSession !== sessionSeq ||
      seq !== qrSeq ||
      !props.open ||
      props.source?.id !== sourceId
    ) {
      return
    }
    qrStatus.value = 'failed'
    qrMessage.value = extractApiError(err)
  } finally {
    if (currentSession === sessionSeq && seq === qrSeq) {
      qrLoading.value = false
    }
  }
}

function sameCookieHosts(a: readonly string[], b: readonly string[]): boolean {
  if (a.length !== b.length) return false
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false
  }
  return true
}

async function initContractAuth(src: S): Promise<void> {
  if (!props.runPluginAuth || !src.auth) return
  const sourceId = src.id
  const currentSession = sessionSeq
  const seq = ++statusSeq

  const defaultTab: ContractAuthTab = src.auth.qr_code
    ? 'qr'
    : src.auth.otp
      ? 'otp'
      : src.auth.password
        ? 'password'
        : src.auth.oauth
          ? 'oauth'
          : 'cookie'
  activeAuthTab.value = defaultTab

  loadingStatus.value = true
  try {
    const res = await props.runPluginAuth(sourceId, { action: 'status' })
    if (
      currentSession !== sessionSeq ||
      seq !== statusSeq ||
      !props.open ||
      props.source?.id !== sourceId
    ) {
      return
    }
    if (res.profile) {
      authProfile.value = res.profile
    }
    if (!sameCookieHosts(src.cookie_hosts, res.source.cookie_hosts)) {
      emit('updated', res.source)
    }
  } catch {
    // ignore initial profile check error
  } finally {
    if (currentSession === sessionSeq && seq === statusSeq) {
      loadingStatus.value = false
    }
  }

  if (
    currentSession === sessionSeq &&
    seq === statusSeq &&
    props.open &&
    props.source?.id === sourceId &&
    !authProfile.value?.logged_in
  ) {
    if (src.auth.qr_code && activeAuthTab.value === 'qr') {
      void startQrLogin()
    } else if (src.auth.password_captcha && activeAuthTab.value === 'password') {
      void fetchPasswordCaptcha()
    }
  }
}

async function fetchPasswordCaptcha(): Promise<void> {
  const src = props.source
  if (!src || !props.runPluginAuth || !src.auth?.password_captcha || pwdCaptchaLoading.value) {
    return
  }
  const sourceId = src.id
  const currentSession = sessionSeq
  const seq = ++captchaSeq
  pwdCaptchaLoading.value = true
  try {
    const res = await props.runPluginAuth(sourceId, { action: 'password_captcha' })
    if (
      currentSession !== sessionSeq ||
      seq !== captchaSeq ||
      !props.open ||
      props.source?.id !== sourceId
    ) {
      return
    }
    pwdCaptchaId.value = res.captcha_id ?? ''
    pwdCaptchaImage.value = res.captcha_image ?? ''
    pwdCaptchaCode.value = ''
    if (!res.ok && res.message) {
      snackbar.show({ message: res.message, tone: 'error' })
    }
  } catch (err) {
    if (
      currentSession !== sessionSeq ||
      seq !== captchaSeq ||
      !props.open ||
      props.source?.id !== sourceId
    ) {
      return
    }
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    if (currentSession === sessionSeq && seq === captchaSeq) {
      pwdCaptchaLoading.value = false
    }
  }
}

function handleSwitchAuthTab(nextVal: string): void {
  const next = nextVal as ContractAuthTab
  if (next === activeAuthTab.value) return
  activeAuthTab.value = next
  if (next !== 'qr') {
    stopQrPoll()
  } else if (props.source?.auth?.qr_code && !qrUrl.value && !qrImage.value && !qrLoading.value) {
    void startQrLogin()
  } else if (
    props.source &&
    qrKey.value &&
    (qrStatus.value === 'waiting' || qrStatus.value === 'scanned')
  ) {
    startQrPollingLoop(props.source.id)
  }

  if (
    next === 'password' &&
    props.source?.auth?.password_captcha &&
    !pwdCaptchaImage.value &&
    !pwdCaptchaLoading.value
  ) {
    void fetchPasswordCaptcha()
  }
}

async function handleSendOtp(): Promise<void> {
  const src = props.source
  const phone = otpPhone.value.trim()
  if (!src || !props.runPluginAuth || !phone || otpSending.value || otpCooldown.value > 0) return
  const sourceId = src.id
  const currentSession = sessionSeq
  const seq = ++actionSeq
  otpSending.value = true
  try {
    const res = await props.runPluginAuth(sourceId, {
      action: 'otp_send',
      country_code: otpCountryCode.value.trim() || '86',
      phone,
    })
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    if (res.ok) {
      startOtpCountdown(res.cooldown_secs ?? 60)
      snackbar.show({
        message: res.message || t('onlineSources.login.otpSentToast'),
      })
    } else {
      snackbar.show({
        message: res.message || t('onlineSources.login.authFailedToast'),
        tone: 'error',
      })
    }
  } catch (err) {
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    if (currentSession === sessionSeq && seq === actionSeq) {
      otpSending.value = false
    }
  }
}

async function handleVerifyOtp(): Promise<void> {
  const src = props.source
  const phone = otpPhone.value.trim()
  const code = otpCode.value.trim()
  if (!src || !props.runPluginAuth || !phone || !code || otpVerifying.value) return
  const sourceId = src.id
  const currentSession = sessionSeq
  const seq = ++actionSeq
  otpVerifying.value = true
  try {
    const res = await props.runPluginAuth(sourceId, {
      action: 'otp_verify',
      country_code: otpCountryCode.value.trim() || '86',
      phone,
      code,
    })
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    statusSeq += 1
    loadingStatus.value = false
    emit('updated', res.source)
    if (res.ok) {
      if (res.profile) authProfile.value = res.profile
      otpCode.value = ''
      emitAuthStateInvalidated(sourceId, res.refreshed_scopes)
      snackbar.show({
        message: res.message || t('onlineSources.login.authSuccessToast'),
      })
    } else {
      snackbar.show({
        message: res.message || t('onlineSources.login.authFailedToast'),
        tone: 'error',
      })
    }
  } catch (err) {
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    if (currentSession === sessionSeq && seq === actionSeq) {
      otpVerifying.value = false
    }
  }
}

async function handlePasswordLogin(): Promise<void> {
  const src = props.source
  const username = pwdUsername.value.trim()
  const password = pwdPassword.value
  const needsCaptcha = Boolean(src?.auth?.password_captcha)
  const captchaCode = pwdCaptchaCode.value.trim()
  if (
    !src ||
    !props.runPluginAuth ||
    !username ||
    !password ||
    (needsCaptcha && !captchaCode) ||
    pwdSubmitting.value
  ) {
    return
  }
  const sourceId = src.id
  const currentSession = sessionSeq
  const seq = ++actionSeq
  pwdSubmitting.value = true
  try {
    const res = await props.runPluginAuth(sourceId, {
      action: 'password_login',
      username,
      password,
      captcha_id: needsCaptcha ? pwdCaptchaId.value || null : null,
      captcha_code: needsCaptcha ? captchaCode : null,
    })
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    statusSeq += 1
    loadingStatus.value = false
    emit('updated', res.source)
    if (res.ok) {
      if (res.profile) authProfile.value = res.profile
      pwdPassword.value = ''
      pwdCaptchaCode.value = ''
      emitAuthStateInvalidated(sourceId, res.refreshed_scopes)
      snackbar.show({
        message: res.message || t('onlineSources.login.authSuccessToast'),
      })
    } else {
      if (needsCaptcha) {
        pwdCaptchaCode.value = ''
        void fetchPasswordCaptcha()
      }
      snackbar.show({
        message: res.message || t('onlineSources.login.authFailedToast'),
        tone: 'error',
      })
    }
  } catch (err) {
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    if (needsCaptcha) {
      pwdCaptchaCode.value = ''
      void fetchPasswordCaptcha()
    }
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    if (currentSession === sessionSeq && seq === actionSeq) {
      pwdSubmitting.value = false
    }
  }
}

function defaultOauthRedirectUri(): string {
  if (typeof window === 'undefined') return 'https://localhost/oauth/callback'
  return `${window.location.origin}/oauth/callback`
}

function parseOauthCallbackCodeAndState(raw: string): { code: string; state: string | null } {
  const trimmed = raw.trim()
  if (!trimmed) return { code: '', state: null }
  if (trimmed.includes('code=')) {
    try {
      const parsed = trimmed.startsWith('http://') || trimmed.startsWith('https://')
        ? new URL(trimmed)
        : new URL(trimmed.startsWith('?') ? trimmed : `?${trimmed}`, 'http://localhost')
      const code = parsed.searchParams.get('code')?.trim() ?? ''
      const state = parsed.searchParams.get('state')?.trim() || oauthState.value || null
      if (code) return { code, state }
    } catch {
      // fall back to raw code
    }
  }
  return { code: trimmed, state: oauthState.value || null }
}

async function handleStartOauth(): Promise<void> {
  const src = props.source
  if (!src || !props.runPluginAuth || !src.auth?.oauth || oauthStarting.value) return
  const sourceId = src.id
  const currentSession = sessionSeq
  const seq = ++actionSeq
  oauthStarting.value = true
  try {
    const res = await props.runPluginAuth(sourceId, {
      action: 'oauth_start',
      redirect_uri: defaultOauthRedirectUri(),
    })
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    oauthUrl.value = res.oauth_url ?? ''
    oauthState.value = res.oauth_state ?? ''
    if (res.ok && oauthUrl.value && isSafeHttpUrl(oauthUrl.value)) {
      window.open(oauthUrl.value, '_blank', 'noopener,noreferrer')
      snackbar.show({ message: res.message || t('onlineSources.login.oauthOpenedToast') })
    } else if (!isSafeHttpUrl(oauthUrl.value)) {
      snackbar.show({ message: t('onlineSources.login.blockedExternalUrl'), tone: 'error' })
    } else {
      snackbar.show({
        message: res.message || t('onlineSources.login.authFailedToast'),
        tone: 'error',
      })
    }
  } catch (err) {
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    if (currentSession === sessionSeq && seq === actionSeq) {
      oauthStarting.value = false
    }
  }
}

async function handleCopyOauthUrl(): Promise<void> {
  if (!oauthUrl.value) return
  try {
    await navigator.clipboard.writeText(oauthUrl.value)
    snackbar.show({ message: t('common.copied') })
  } catch {
    snackbar.show({ message: t('onlineSources.edit.copyFailed'), tone: 'error' })
  }
}

async function handleExchangeOauth(): Promise<void> {
  const src = props.source
  const { code, state } = parseOauthCallbackCodeAndState(oauthCallbackInput.value)
  if (!src || !props.runPluginAuth || !code || oauthExchanging.value) return
  const sourceId = src.id
  const currentSession = sessionSeq
  const seq = ++actionSeq
  oauthExchanging.value = true
  try {
    const res = await props.runPluginAuth(sourceId, {
      action: 'oauth_exchange',
      code,
      state,
      redirect_uri: defaultOauthRedirectUri(),
    })
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    statusSeq += 1
    loadingStatus.value = false
    emit('updated', res.source)
    if (res.ok) {
      if (res.profile) authProfile.value = res.profile
      oauthCallbackInput.value = ''
      emitAuthStateInvalidated(sourceId, res.refreshed_scopes)
      snackbar.show({
        message: res.message || t('onlineSources.login.authSuccessToast'),
      })
    } else {
      snackbar.show({
        message: res.message || t('onlineSources.login.authFailedToast'),
        tone: 'error',
      })
    }
  } catch (err) {
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    if (currentSession === sessionSeq && seq === actionSeq) {
      oauthExchanging.value = false
    }
  }
}

async function handleCookieLogin(): Promise<void> {
  const src = props.source
  const cookie = cookieInput.value.trim()
  if (!src || !props.runPluginAuth || !cookie || cookieSubmitting.value) return
  const sourceId = src.id
  const currentSession = sessionSeq
  const seq = ++actionSeq
  cookieSubmitting.value = true
  try {
    const res = await props.runPluginAuth(sourceId, {
      action: 'cookie_login',
      cookie,
    })
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    statusSeq += 1
    loadingStatus.value = false
    emit('updated', res.source)
    if (res.ok) {
      if (res.profile) authProfile.value = res.profile
      cookieInput.value = ''
      emitAuthStateInvalidated(sourceId, res.refreshed_scopes)
      snackbar.show({
        message: res.message || t('onlineSources.login.authSuccessToast'),
      })
    } else {
      snackbar.show({
        message: res.message || t('onlineSources.login.authFailedToast'),
        tone: 'error',
      })
    }
  } catch (err) {
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    if (currentSession === sessionSeq && seq === actionSeq) {
      cookieSubmitting.value = false
    }
  }
}

async function handleContractLogout(): Promise<void> {
  const src = props.source
  if (!src || !props.runPluginAuth || loggingOut.value) return
  const sourceId = src.id
  const currentSession = sessionSeq
  const seq = ++actionSeq
  loggingOut.value = true
  try {
    const res = await props.runPluginAuth(sourceId, { action: 'logout' })
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    statusSeq += 1
    loadingStatus.value = false
    authProfile.value = res.profile ?? { logged_in: false }
    hydrateSettingsFromSource(res.source)
    emit('updated', res.source)
    emitAuthStateInvalidated(sourceId, res.refreshed_scopes)
    snackbar.show({
      message: res.message || t('onlineSources.login.loggedOutToast'),
    })
    if (src.auth?.qr_code && activeAuthTab.value === 'qr') {
      void startQrLogin()
    } else if (src.auth?.password_captcha && activeAuthTab.value === 'password') {
      void fetchPasswordCaptcha()
    }
  } catch (err) {
    if (currentSession !== sessionSeq || seq !== actionSeq || !props.open || props.source?.id !== sourceId) return
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    if (currentSession === sessionSeq && seq === actionSeq) {
      loggingOut.value = false
    }
  }
}

function selectOptionsFor(field: PluginSettingFieldDto): SelectOption[] {
  return (field.options ?? []).map((opt) => ({
    label: opt.label,
    value: opt.value,
  }))
}

async function handleSaveSettings(): Promise<void> {
  const src = props.source
  if (!src || !props.updatePluginSettings || savingSettings.value) return
  const sourceId = src.id
  const currentSession = sessionSeq
  savingSettings.value = true
  try {
    const updated = await props.updatePluginSettings(sourceId, { ...settingsDraft })
    hydrateSettingsFromSource(updated)
    emit('updated', updated)
    snackbar.show({ message: t('onlineSources.login.settingsSavedToast') })
    if (hasContractAuth.value && props.runPluginAuth) {
      const seq = ++statusSeq
      try {
        const res = await props.runPluginAuth(sourceId, { action: 'status' })
        if (
          currentSession === sessionSeq &&
          seq === statusSeq &&
          props.open &&
          props.source?.id === sourceId &&
          res.profile
        ) {
          const prevLoggedIn = Boolean(authProfile.value?.logged_in)
          authProfile.value = res.profile
          if (Boolean(res.profile.logged_in) !== prevLoggedIn) {
            emitAuthStateInvalidated(sourceId, res.source.auth?.refreshes)
          }
        }
      } catch {
        // ignore post-save status check errors
      }
    }
  } catch (err) {
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    savingSettings.value = false
  }
}

watch(
  [() => props.open, () => props.source?.id],
  ([isOpen, srcId], prev) => {
    const [prevOpen, prevId] = prev ?? [false, undefined]
    if (isOpen === prevOpen && srcId === prevId) return
    resetEditorState()
    if (!isOpen || !srcId || !props.source) return
    hydrateSettingsFromSource(props.source)
    if (hasContractAuth.value) {
      void initContractAuth(props.source)
    }
  },
  { immediate: true },
)
</script>

<template><Dialog :open="open && Boolean(source)" @update:open="(v: boolean) => { if (!v) { emit('close') } }"><DialogContent class="flex flex-col sm:max-w-lg"><DialogTitle class="sr-only">Dialog</DialogTitle><template v-if="source"><div class="flex min-w-0 flex-1 items-start gap-3">
        <div
          class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground"
        >
          <LuKeyRound class="h-5 w-5" aria-hidden="true" />
        </div><div class="min-w-0 flex-1">
          <div class="flex flex-wrap items-center gap-2">
            <h2 class="text-lg font-semibold truncate text-foreground">
              {{
                t('onlineSources.login.title', {
                  domain: domainLabel,
                  name: source.name,
                })
              }}
            </h2><span
              v-if="authProfile?.logged_in"
              class="text-[11px] font-medium inline-flex items-center gap-1 rounded-full bg-success/15 px-2.5 py-0.5 text-success"
            >
              <LuCheckCircle2 class="h-3.5 w-3.5" aria-hidden="true" /><span>{{ t('onlineSources.login.loggedInBadge') }}</span>
            </span><span
              v-else-if="source.cookie_hosts.length > 0"
              class="text-[11px] font-medium rounded-full bg-secondary px-2.5 py-0.5 text-secondary-foreground"
            >
              {{ t('onlineSources.login.cookieStored', { count: source.cookie_hosts.length }) }}
            </span>
          </div><p class="text-xs mt-0.5 text-muted-foreground">
            <template v-if="source.auth?.description">
              {{ source.auth.description }}
            </template><template v-else-if="source.cookie_hosts.length > 0">
              {{
                t('onlineSources.login.cookieHostsPrefix', {
                  hosts: source.cookie_hosts.slice(0, 3).join(', '),
                })
              }}{{ source.cookie_hosts.length > 3 ? t('onlineSources.login.cookieHostsMore') : '' }}
            </template><template v-else>
              {{ t('onlineSources.login.subtitleEmpty') }}
            </template>
          </p>
        </div>
      </div></template><div v-if="source" class="flex flex-col gap-4 py-1">
      <!-- 1. Plugin v2 Contract Auth Section --><template v-if="hasContractAuth">
        <!-- Profile Status Card --><div
          v-if="loadingStatus"
          class="text-xs flex items-center gap-2 rounded-lg bg-muted px-4 py-3 text-muted-foreground"
        >
          <LuLoader2 class="h-4 w-4 animate-spin" aria-hidden="true" /><span>{{ t('onlineSources.login.checkingStatus') }}</span>
        </div><div
          v-else-if="authProfile?.logged_in"
          data-contract-auth-profile
          class="flex items-center justify-between gap-3 rounded-lg bg-success/15/45 px-4 py-3"
        >
          <div class="flex min-w-0 items-center gap-3">
            <img
              v-if="resolvedProfileAvatar"
              :src="resolvedProfileAvatar"
              alt=""
              class="h-10 w-10 shrink-0 rounded-full object-cover"
            /><div
              v-else
              class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-success/15 text-success"
            >
              <LuUserCheck class="h-5 w-5" aria-hidden="true" />
            </div><div class="min-w-0">
              <div class="flex flex-wrap items-center gap-2">
                <span class="text-sm font-medium truncate text-foreground">
                  {{
                    authProfile.nickname ||
                    authProfile.user_id ||
                    t('onlineSources.login.loggedInBadge')
                  }}
                </span><span
                  v-if="authProfile.vip_label"
                  class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 text-foreground"
                >
                  {{ authProfile.vip_label }}
                </span>
              </div><p
                v-if="authProfile.user_id || authProfile.message"
                class="text-xs truncate text-muted-foreground"
              >
                {{
                  [
                    authProfile.user_id ? `ID: ${authProfile.user_id}` : '',
                    authProfile.message || '',
                  ]
                    .filter(Boolean)
                    .join(' · ')
                }}
              </p>
            </div>
          </div><button
            v-if="
              source.auth?.has_logout ||
              authProfile?.logged_in ||
              (source.cookie_hosts && source.cookie_hosts.length > 0)
            "
            type="button"
            :disabled="loggingOut"
            class="inline-flex h-9 items-center justify-center gap-2 rounded-md bg-secondary px-4 text-sm font-medium text-secondary-foreground shadow-xs hover:bg-secondary/80 cursor-pointer disabled:opacity-50 shrink-0"
            @click="handleContractLogout"
          >
            <LuLoader2 v-if="loggingOut" class="h-4 w-4 animate-spin" /><LuLogOut v-else class="h-4 w-4" /><span>{{ t('onlineSources.login.logoutBtn') }}</span>
          </button>
        </div><!-- Auth Method Tabs & Forms (hidden while checking status or when already logged in) --><div
          v-else-if="contractAuthTabs.length > 0"
          class="flex flex-col gap-3.5 rounded-lg bg-muted p-4"
        >
          <TabBar v-if="contractAuthTabs.length > 1" :model-value="activeAuthTab" :tabs="contractAuthTabs" @update:model-value="handleSwitchAuthTab" /><!-- QR Code Tab --><div
            v-if="activeAuthTab === 'qr' && source.auth?.qr_code"
            data-contract-auth-qr
            class="flex flex-col items-center justify-center gap-3 py-2 text-center"
          >
            <div class="flex items-center justify-center rounded-lg bg-white p-3 shadow-xs">
              <div
                v-if="qrLoading"
                class="flex h-44 w-44 items-center justify-center text-muted-foreground"
              >
                <LuLoader2 class="h-7 w-7 animate-spin text-primary" />
              </div><img
                v-else-if="contractQrDataImage"
                :src="contractQrDataImage"
                alt="QR Code"
                class="h-44 w-44 object-contain select-none"
              /><!-- eslint-disable-next-line vue/no-v-html --><div
                v-else-if="contractQrSvg"
                data-qrcode-svg
                class="h-44 w-44 [&>svg]:block [&>svg]:h-full [&>svg]:w-full"
                v-html="contractQrSvg"
              /><div
                v-else
                class="flex h-44 w-44 flex-col items-center justify-center gap-2 px-3 text-muted-foreground"
              >
                <LuQrCode class="h-8 w-8 opacity-60" /><span class="text-xs">{{ t('onlineSources.login.qrGenerateHint') }}</span>
              </div>
            </div><div class="flex flex-wrap items-center justify-center gap-2">
              <span
                class="text-[11px] font-medium rounded-full px-2.5 py-0.5"
                :class="qrStatus === 'confirmed' ? 'bg-success/15 text-success' : qrStatus === 'expired' || qrStatus === 'failed' ? 'bg-destructive/15 text-destructive' : 'bg-muted text-muted-foreground'"
              >
                {{
                  qrMessage ||
                  (qrStatus === 'scanned'
                    ? t('onlineSources.login.qrScannedHint')
                    : qrStatus === 'confirmed'
                      ? t('onlineSources.login.authSuccessToast')
                      : qrStatus === 'expired'
                        ? t('onlineSources.login.qrExpiredHint')
                        : t('onlineSources.login.qrcodeScanHint'))
                }}
              </span><button
                type="button"
                :disabled="qrLoading"
                class="inline-flex h-9 items-center justify-center gap-2 rounded-md px-3 text-sm font-medium hover:bg-accent hover:text-accent-foreground cursor-pointer disabled:opacity-50 px-2.5 text-xs"
                @click="startQrLogin"
              >
                <LuRefreshCw class="h-3.5 w-3.5" :class="qrLoading ? 'animate-spin' : ''" /><span>{{ t('onlineSources.login.clickToRefresh') }}</span>
              </button>
            </div>
          </div><!-- SMS OTP Tab --><form
            v-else-if="activeAuthTab === 'otp' && source.auth?.otp"
            data-contract-auth-otp
            class="flex flex-col gap-3"
            @submit.prevent="handleVerifyOtp"
          >
            <div class="flex gap-2.5">
              <div class="w-24 shrink-0">
                <label class="mb-1 block text-xs text-muted-foreground">
                  {{ t('onlineSources.login.countryCodeLabel') }}
                </label><input
                  v-model="otpCountryCode"
                  type="text"
                  class="flex rounded-md border border-input bg-transparent px-3 py-1.5 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 h-10 w-full text-sm"
                  placeholder="86"
                />
              </div><div class="min-w-0 flex-1">
                <label class="mb-1 block text-xs text-muted-foreground">
                  {{ t('onlineSources.login.phoneLabel') }}
                </label><input
                  v-model="otpPhone"
                  type="tel"
                  autocomplete="tel"
                  class="flex rounded-md border border-input bg-transparent px-3 py-1.5 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 h-10 w-full text-sm"
                  :placeholder="t('onlineSources.login.phonePlaceholder')"
                />
              </div>
            </div><div class="flex items-end gap-2.5">
              <div class="min-w-0 flex-1">
                <label class="mb-1 block text-xs text-muted-foreground">
                  {{ t('onlineSources.login.otpCodeLabel') }}
                </label><input
                  v-model="otpCode"
                  type="text"
                  inputmode="numeric"
                  autocomplete="one-time-code"
                  class="flex rounded-md border border-input bg-transparent px-3 py-1.5 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 h-10 w-full text-sm"
                  :placeholder="t('onlineSources.login.otpCodePlaceholder')"
                />
              </div><button
                type="button"
                :disabled="!otpPhone.trim() || otpSending || otpCooldown > 0"
                class="inline-flex h-9 items-center justify-center gap-2 rounded-md bg-secondary px-4 text-sm font-medium text-secondary-foreground shadow-xs hover:bg-secondary/80 cursor-pointer disabled:opacity-50 h-10 shrink-0"
                @click="handleSendOtp"
              >
                <LuLoader2 v-if="otpSending" class="h-4 w-4 animate-spin" /><span>
                  {{
                    otpCooldown > 0
                      ? t('onlineSources.login.sendOtpCooldownBtn', { secs: otpCooldown })
                      : t('onlineSources.login.sendOtpBtn')
                  }}
                </span>
              </button>
            </div><button
              type="submit"
              :disabled="!otpPhone.trim() || !otpCode.trim() || otpVerifying"
              class="inline-flex h-9 items-center justify-center gap-2 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground shadow-xs hover:bg-primary/90 cursor-pointer disabled:opacity-50 mt-1 w-full justify-center"
            >
              <LuLoader2 v-if="otpVerifying" class="h-4 w-4 animate-spin" /><span>{{ t('onlineSources.login.submitLoginBtn') }}</span>
            </button>
          </form><!-- Username + Password Tab --><form
            v-else-if="activeAuthTab === 'password' && source.auth?.password"
            data-contract-auth-password
            class="flex flex-col gap-3"
            @submit.prevent="handlePasswordLogin"
          >
            <div>
              <label class="mb-1 block text-xs text-muted-foreground">
                {{ t('auth.username') }}
              </label><input
                v-model="pwdUsername"
                type="text"
                autocomplete="off"
                class="flex rounded-md border border-input bg-transparent px-3 py-1.5 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 h-10 w-full text-sm"
                :placeholder="t('onlineSources.login.accountPlaceholder')"
              />
            </div><div>
              <label class="mb-1 block text-xs text-muted-foreground">
                {{ t('auth.password') }}
              </label><input
                v-model="pwdPassword"
                type="password"
                autocomplete="off"
                class="flex rounded-md border border-input bg-transparent px-3 py-1.5 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 h-10 w-full text-sm"
                :placeholder="t('onlineSources.login.passwordPlaceholder')"
              />
            </div><div v-if="source.auth?.password_captcha">
              <label class="mb-1 block text-xs text-muted-foreground">
                {{ t('onlineSources.login.captchaLabel') }}
              </label><div class="flex items-center gap-2.5">
                <input
                  v-model="pwdCaptchaCode"
                  type="text"
                  autocomplete="off"
                  class="flex rounded-md border border-input bg-transparent px-3 py-1.5 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 h-10 min-w-0 flex-1 text-sm"
                  :placeholder="t('onlineSources.login.captchaPlaceholder')"
                /><button
                  type="button"
                  :disabled="pwdCaptchaLoading"
                  :title="t('onlineSources.login.captchaRefreshTitle')"
                  class="flex h-10 w-32 shrink-0 cursor-pointer items-center justify-center overflow-hidden rounded-md border border-border bg-white px-1"
                  @click="fetchPasswordCaptcha"
                >
                  <LuLoader2
                    v-if="pwdCaptchaLoading"
                    class="h-4 w-4 animate-spin text-primary"
                  /><img
                    v-else-if="resolvedCaptchaImage"
                    :src="resolvedCaptchaImage"
                    alt="Captcha"
                    class="h-full w-full object-contain select-none"
                  /><span v-else class="flex items-center gap-1 text-xs text-neutral-600">
                    <LuRefreshCw class="h-3.5 w-3.5" />
                  </span>
                </button>
              </div>
            </div><button
              type="submit"
              :disabled="
                !pwdUsername.trim() ||
                !pwdPassword ||
                (Boolean(source.auth?.password_captcha) && !pwdCaptchaCode.trim()) ||
                pwdSubmitting
              "
              class="inline-flex h-9 items-center justify-center gap-2 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground shadow-xs hover:bg-primary/90 cursor-pointer disabled:opacity-50 mt-1 w-full justify-center"
            >
              <LuLoader2 v-if="pwdSubmitting" class="h-4 w-4 animate-spin" /><span>{{ t('onlineSources.login.submitLoginBtn') }}</span>
            </button>
          </form><!-- OAuth2 / PKCE Tab --><form
            v-else-if="activeAuthTab === 'oauth' && source.auth?.oauth"
            data-contract-auth-oauth
            class="flex flex-col gap-3"
            @submit.prevent="handleExchangeOauth"
          >
            <p class="text-xs text-muted-foreground">
              {{ t('onlineSources.login.oauthHint') }}
            </p><div class="flex flex-wrap items-center gap-2">
              <button
                type="button"
                :disabled="oauthStarting"
                class="inline-flex h-9 items-center justify-center gap-2 rounded-md bg-secondary px-4 text-sm font-medium text-secondary-foreground shadow-xs hover:bg-secondary/80 cursor-pointer disabled:opacity-50 flex-1 justify-center"
                @click="handleStartOauth"
              >
                <LuLoader2 v-if="oauthStarting" class="h-4 w-4 animate-spin" /><LuExternalLink v-else class="h-4 w-4" /><span>{{ t('onlineSources.login.oauthStartBtn') }}</span>
              </button><button
                v-if="oauthUrl"
                type="button"
                class="inline-flex h-9 items-center justify-center gap-2 rounded-md px-3 text-sm font-medium hover:bg-accent hover:text-accent-foreground cursor-pointer disabled:opacity-50 shrink-0"
                @click="handleCopyOauthUrl"
              >
                <LuCopy class="h-4 w-4" /><span>{{ t('onlineSources.login.oauthCopyLinkBtn') }}</span>
              </button>
            </div><div>
              <label class="mb-1 block text-xs text-muted-foreground">
                {{ t('onlineSources.login.oauthCallbackLabel') }}
              </label><input
                v-model="oauthCallbackInput"
                type="text"
                autocomplete="off"
                class="flex rounded-md border border-input bg-transparent px-3 py-1.5 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 h-10 w-full font-mono text-xs"
                :placeholder="t('onlineSources.login.oauthCallbackPlaceholder')"
              />
            </div><button
              type="submit"
              :disabled="!oauthCallbackInput.trim() || oauthExchanging"
              class="inline-flex h-9 items-center justify-center gap-2 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground shadow-xs hover:bg-primary/90 cursor-pointer disabled:opacity-50 w-full justify-center"
            >
              <LuLoader2 v-if="oauthExchanging" class="h-4 w-4 animate-spin" /><span>{{ t('onlineSources.login.oauthSubmitBtn') }}</span>
            </button>
          </form><!-- Cookie Tab --><form
            v-else-if="activeAuthTab === 'cookie' && source.auth?.cookie"
            data-contract-auth-cookie
            class="flex flex-col gap-2.5"
            @submit.prevent="handleCookieLogin"
          >
            <p class="text-xs text-muted-foreground">
              {{ source.auth.cookie_hint || t('onlineSources.login.cookieHintDefault') }}
            </p><textarea
              v-model="cookieInput"
              rows="4"
              class="flex rounded-md border border-input bg-transparent px-3 py-1.5 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 w-full py-2 font-mono text-xs"
              placeholder="MUSIC_U=...; __csrf=...;"
            /><button
              type="submit"
              :disabled="!cookieInput.trim() || cookieSubmitting"
              class="inline-flex h-9 items-center justify-center gap-2 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground shadow-xs hover:bg-primary/90 cursor-pointer disabled:opacity-50 w-full justify-center"
            >
              <LuLoader2 v-if="cookieSubmitting" class="h-4 w-4 animate-spin" /><span>{{ t('onlineSources.login.saveCookieBtn') }}</span>
            </button>
          </form>
        </div>
      </template><!-- 2. Declarative Plugin Settings --><div
        v-if="hasDeclarativeSettings"
        data-plugin-settings-section
        class="flex flex-col gap-3 rounded-lg bg-muted p-4"
      >
        <div class="flex items-center gap-2">
          <LuSlidersHorizontal class="h-4 w-4 text-primary" aria-hidden="true" /><h3 class="text-sm font-medium text-foreground">
            {{ t('onlineSources.login.settingsSectionTitle') }}
          </h3>
        </div><div class="flex flex-col gap-3">
          <template v-for="(field, fIdx) in visibleSettingsSchema" :key="field.key || `group-${fIdx}`">
            <!-- Group Container --><div
              v-if="field.type === 'group'"
              data-plugin-settings-group
              class="flex flex-col gap-2.5 rounded-md bg-muted/70 p-3.5"
            >
              <div v-if="field.label || field.description">
                <p v-if="field.label" class="text-xs font-medium text-foreground">
                  {{ field.label }}
                </p><p v-if="field.description" class="text-xs text-muted-foreground">
                  {{ field.description }}
                </p>
              </div><div
                v-for="subField in field.items ?? []"
                :key="subField.key"
                class="flex flex-col gap-1"
              >
                <div
                  v-if="subField.type === 'switch'"
                  class="flex items-center justify-between gap-3 py-1"
                >
                  <div class="min-w-0">
                    <p class="text-sm text-foreground">{{ subField.label }}</p><p v-if="subField.description" class="text-xs text-muted-foreground">
                      {{ subField.description }}
                    </p>
                  </div><Switch :model-value="Boolean(settingsDraft[subField.key])" @update:model-value="settingsDraft[subField.key] = $event" />
                </div><template v-else-if="subField.type === 'select'">
                  <label class="text-xs font-medium text-muted-foreground">
                    {{ subField.label }}
                  </label><SimpleSelect size="sm" :model-value="String(settingsDraft[subField.key] ?? '')" :options="selectOptionsFor(subField)" @update:model-value="settingsDraft[subField.key] = $event" /><p v-if="subField.description" class="text-xs text-muted-foreground">
                    {{ subField.description }}
                  </p>
                </template><template v-else>
                  <label class="text-xs font-medium text-muted-foreground">
                    {{ subField.label }}
                  </label><input
                    :value="String(settingsDraft[subField.key] ?? '')"
                    :type="subField.type === 'password' ? 'password' : 'text'"
                    :autocomplete="subField.type === 'password' ? 'off' : undefined"
                    :placeholder="subField.placeholder || ''"
                    class="flex rounded-md border border-input bg-transparent px-3 py-1.5 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 h-9 w-full text-xs"
                    @input="settingsDraft[subField.key] = ($event.target as HTMLInputElement).value"
                  /><p v-if="subField.description" class="text-xs text-muted-foreground">
                    {{ subField.description }}
                  </p>
                </template>
              </div><p
                v-if="field.footer"
                class="border-t border-border/40 pt-2 text-xs text-muted-foreground"
              >
                {{ field.footer }}
              </p>
            </div><!-- Flat Leaf Field --><div v-else class="flex flex-col gap-1">
              <div
                v-if="field.type === 'switch'"
                class="flex items-center justify-between gap-3 py-1"
              >
                <div class="min-w-0">
                  <p class="text-sm text-foreground">{{ field.label }}</p><p v-if="field.description" class="text-xs text-muted-foreground">
                    {{ field.description }}
                  </p>
                </div><Switch :model-value="Boolean(settingsDraft[field.key])" @update:model-value="settingsDraft[field.key] = $event" />
              </div><template v-else-if="field.type === 'select'">
                <label class="text-xs font-medium text-muted-foreground">
                  {{ field.label }}
                </label><SimpleSelect size="sm" :model-value="String(settingsDraft[field.key] ?? '')" :options="selectOptionsFor(field)" @update:model-value="settingsDraft[field.key] = $event" /><p v-if="field.description" class="text-xs text-muted-foreground">
                  {{ field.description }}
                </p>
              </template><template v-else>
                <label class="text-xs font-medium text-muted-foreground">
                  {{ field.label }}
                </label><input
                  :value="String(settingsDraft[field.key] ?? '')"
                  :type="field.type === 'password' ? 'password' : 'text'"
                  :autocomplete="field.type === 'password' ? 'off' : undefined"
                  :placeholder="field.placeholder || ''"
                  class="flex rounded-md border border-input bg-transparent px-3 py-1.5 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 h-9 w-full text-xs"
                  @input="settingsDraft[field.key] = ($event.target as HTMLInputElement).value"
                /><p v-if="field.description" class="text-xs text-muted-foreground">
                  {{ field.description }}
                </p>
              </template>
            </div>
          </template>
        </div><div class="flex justify-end pt-1">
          <button
            type="button"
            :disabled="savingSettings"
            class="inline-flex h-9 items-center justify-center gap-2 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground shadow-xs hover:bg-primary/90 cursor-pointer disabled:opacity-50"
            @click="handleSaveSettings"
          >
            <LuLoader2 v-if="savingSettings" class="h-4 w-4 animate-spin" /><span>
              {{
                savingSettings
                  ? t('onlineSources.login.savingVariableBtn')
                  : t('onlineSources.login.saveSettingsBtn')
              }}
            </span>
          </button>
        </div>
      </div>
    </div><DialogFooter><div class="flex w-full items-center justify-end gap-2">
        <button
          type="button"
          class="inline-flex h-9 items-center justify-center gap-2 rounded-md bg-secondary px-4 text-sm font-medium text-secondary-foreground shadow-xs hover:bg-secondary/80 cursor-pointer disabled:opacity-50"
          @click="emit('close')"
        >
          {{ t('onlineSources.login.doneBtn') }}
        </button>
      </div></DialogFooter></DialogContent></Dialog></template>
