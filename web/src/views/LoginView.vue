<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { LuAlertCircle, LuEye, LuEyeOff } from 'vue-icons-plus/lu'
import ThemePopover from '@/components/ThemePopover.vue'
import { MdButton, MdCard, MdIconButton, MdTextField } from '@/components/ui'
import { useAppClientStore } from '@/stores/appServers'
import { useAuthStore } from '@/stores/auth'
import { useThemeStore } from '@/stores/theme'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const appClientStore = useAppClientStore()
const authStore = useAuthStore()
const themeStore = useThemeStore()

const username = ref('')
const password = ref('')
const showPassword = ref(false)
const submitting = ref(false)
const redeemingPair = ref(false)
const errorMsg = ref('')

onMounted(async () => {
  const rawPair = typeof route.query.pair === 'string' ? route.query.pair.trim() : ''
  if (!rawPair) return

  const rawHostId = typeof route.query.host === 'string' ? route.query.host.trim() : ''
  const rawAlts = typeof route.query.alts === 'string' ? route.query.alts.trim() : ''

  // Strip one-time ticket and address hints from URL immediately so they never linger in history
  const cleanedQuery = { ...route.query }
  delete cleanedQuery.pair
  delete cleanedQuery.host
  delete cleanedQuery.alts
  await router.replace({ path: route.path, query: cleanedQuery })

  if (rawHostId) {
    const candidates = [
      typeof window !== 'undefined' ? window.location.origin : '',
      ...rawAlts.split(',').map((s) => s.trim()),
    ].filter(Boolean)
    appClientStore.registerHostCandidates(rawHostId, candidates)
  }

  redeemingPair.value = true
  submitting.value = true
  errorMsg.value = ''
  try {
    await authStore.redeemPairTicket(rawPair)
    await router.replace('/')
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    redeemingPair.value = false
    submitting.value = false
  }
})

async function onSubmit(): Promise<void> {
  errorMsg.value = ''
  submitting.value = true
  try {
    await authStore.login(username.value, password.value)
    await router.replace('/')
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    submitting.value = false
  }
}
</script>

<template>
  <div class="safe-pb flex min-h-screen flex-col bg-surface text-on-surface">
    <header class="safe-pt safe-px">
      <div class="flex items-center justify-between px-4 py-3.5 sm:px-6 sm:py-4">
        <div class="flex items-center gap-2.5">
          <img
            :src="themeStore.appIconSrc"
            alt=""
            aria-hidden="true"
            class="h-10 w-10 shrink-0 select-none"
          />
          <span class="text-title-medium tracking-tight">{{ t('app.name') }}</span>
        </div>
        <ThemePopover show-language />
      </div>
    </header>

    <main
      class="flex flex-1 items-center justify-center py-4 pl-[calc(var(--safe-area-left)+1rem)] pr-[calc(var(--safe-area-right)+1rem)]"
    >
      <MdCard
        variant="elevated"
        padding="lg"
        class="w-full max-w-md rounded-corner-xl"
      >
        <div class="mb-6">
          <h1 class="text-headline-small text-on-surface">
            {{ t('auth.loginTitle') }}
          </h1>
          <p class="text-body-small mt-1 text-on-surface-variant">
            {{ t('auth.loginSubtitle') }}
          </p>
        </div>

        <div
          v-if="redeemingPair"
          role="status"
          class="text-body-small mb-4 rounded-corner-md bg-secondary-container px-4 py-3 text-on-secondary-container"
        >
          {{ t('auth.redeemingPairHint') }}
        </div>

        <div
          v-if="errorMsg"
          role="alert"
          class="text-body-small mb-4 flex items-start gap-2 rounded-corner-md bg-error-container px-4 py-3 text-on-error-container"
        >
          <LuAlertCircle class="mt-0.5 h-4 w-4 shrink-0" />
          <span>{{ errorMsg }}</span>
        </div>

        <form class="space-y-4" @submit.prevent="onSubmit">
          <MdTextField
            v-model="username"
            type="text"
            required
            autocomplete="username"
            :label="t('auth.username')"
            :placeholder="t('auth.usernamePlaceholder')"
            :disabled="submitting"
          />

          <MdTextField
            v-model="password"
            :type="showPassword ? 'text' : 'password'"
            required
            autocomplete="current-password"
            :label="t('auth.password')"
            :placeholder="t('auth.passwordPlaceholder')"
            :disabled="submitting"
          >
            <template #trailing>
              <MdIconButton
                size="sm"
                :icon="showPassword ? LuEyeOff : LuEye"
                :aria-label="showPassword ? t('auth.hidePassword') : t('auth.showPassword')"
                @click="showPassword = !showPassword"
              />
            </template>
          </MdTextField>

          <MdButton
            type="submit"
            variant="filled"
            block
            :loading="submitting"
            class="mt-2"
          >
            {{ submitting ? t('common.loading') : t('auth.signInBtn') }}
          </MdButton>
        </form>
      </MdCard>
    </main>
  </div>
</template>
