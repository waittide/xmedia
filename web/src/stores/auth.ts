import { computed, ref, watch } from 'vue'
import { defineStore } from 'pinia'
import { getActiveAppServerBaseUrl, setActiveAppServerContext } from '@/api/appHost'
import { ApiRequestError, api } from '@/api/client'
import { setHomeCacheUser } from '@/config/homeCache'
import { useAppClientStore } from '@/stores/appServers'
import { resetAllSessionState } from '@/stores/sessionReset'
import { useThemeStore } from '@/stores/theme'
import { setCanManageCustomFonts } from '@/theme/customFonts'
import type { AuthSessionDto, MediaKind, SystemCapabilitiesDto, UserDto } from '@/types/api'

export const useAuthStore = defineStore('auth', () => {
  const user = ref<UserDto | null>(null)
  const capabilities = ref<SystemCapabilitiesDto | null>(null)
  const needsSetup = ref(false)
  const initialized = ref(false)

  const isAuthenticated = computed(() => user.value !== null)
  const isAdmin = computed(() => user.value?.role === 'admin')
  watch(isAdmin, (allowed) => setCanManageCustomFonts(allowed), { immediate: true })
  const enabledModules = computed<MediaKind[]>(
    () => capabilities.value?.modules ?? ['book', 'comic', 'music', 'video'],
  )

  function hasModule(kind: MediaKind): boolean {
    return enabledModules.value.includes(kind)
  }

  let bootstrapPromise: Promise<void> | null = null

  async function bootstrap(): Promise<void> {
    if (initialized.value) return
    if (bootstrapPromise) return bootstrapPromise

    bootstrapPromise = (async () => {
      const themeStore = useThemeStore()
      try {
        const [cap, status] = await Promise.all([api.capabilities(), api.setupStatus()])
        capabilities.value = cap
        if (cap.host_id && typeof window !== 'undefined') {
          const origin = getActiveAppServerBaseUrl() || window.location.origin
          useAppClientStore().registerHostCandidates(cap.host_id, [origin], window.location.host)
        }
        needsSetup.value = status.needs_setup
        if (!status.needs_setup) {
          try {
            const me = await api.me()
            user.value = me
            setHomeCacheUser(me.id)
            themeStore.hydrateFromUser(me.preferences)
          } catch (err) {
            if (err instanceof ApiRequestError && (err.status === 401 || err.status === 403)) {
              if (user.value !== null) {
                clearLocalSession()
              }
            }
          }
        }
        initialized.value = true
      } finally {
        bootstrapPromise = null
      }
    })()

    return bootstrapPromise
  }

  function applyAuthenticatedUser(nextUser: UserDto): void {
    const themeStore = useThemeStore()
    if (user.value && user.value.id !== nextUser.id) {
      resetAllSessionState()
    }
    user.value = nextUser
    setHomeCacheUser(nextUser.id)
    themeStore.hydrateFromUser(nextUser.preferences)
  }

  async function setupAdmin(payload: {
    username: string
    display_name?: string
    password: string
  }): Promise<void> {
    const session = await api.setupAdmin(payload)
    resetAllSessionState()
    needsSetup.value = false
    applyAuthenticatedUser(session.user)
  }

  async function login(username: string, password: string): Promise<void> {
    const session = await api.login({ username, password })
    if (getActiveAppServerBaseUrl() && session.token) {
      setActiveAppServerContext({ token: session.token })
    }
    resetAllSessionState()
    applyAuthenticatedUser(session.user)
  }

  async function redeemPairTicket(ticket: string): Promise<AuthSessionDto> {
    const session = await api.redeemPairTicket(ticket)
    if (getActiveAppServerBaseUrl() && session.token) {
      setActiveAppServerContext({ token: session.token })
    }
    resetAllSessionState()
    needsSetup.value = false
    applyAuthenticatedUser(session.user)
    return session
  }

  function clearLocalSession(): void {
    user.value = null
    setHomeCacheUser(null)
    resetAllSessionState()
  }

  async function logout(): Promise<void> {
    try {
      await api.logout()
    } catch {
      // ignore
    }
    clearLocalSession()
  }

  function applySession(session: AuthSessionDto): void {
    needsSetup.value = false
    applyAuthenticatedUser(session.user)
  }

  function setUser(next: UserDto): void {
    user.value = next
    setHomeCacheUser(next.id)
  }

  return {
    user,
    capabilities,
    needsSetup,
    initialized,
    isAuthenticated,
    isAdmin,
    enabledModules,
    hasModule,
    bootstrap,
    setupAdmin,
    login,
    redeemPairTicket,
    applySession,
    clearLocalSession,
    logout,
    setUser,
  }
})
