<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { LuAlertCircle, LuEye, LuEyeOff } from 'vue-icons-plus/lu'
import ThemePopover from '@/components/ThemePopover.vue'
import {
  Alert,
  AlertDescription,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Input,
  Label,
} from '@/components/ui'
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
  <div class="safe-pb flex min-h-screen flex-col bg-background text-foreground">
    <header class="safe-pt safe-px border-b border-border/60">
      <div class="flex h-14 items-center justify-between px-4 sm:px-6">
        <div class="flex items-center gap-2.5">
          <img
            :src="themeStore.appIconSrc"
            alt=""
            aria-hidden="true"
            class="size-8 shrink-0 rounded-md select-none"
          />
          <span class="text-sm font-semibold tracking-tight">{{ t('app.name') }}</span>
        </div>
        <ThemePopover show-language />
      </div>
    </header>

    <main class="flex flex-1 items-center justify-center p-4">
      <Card class="w-full max-w-sm">
        <CardHeader class="p-6 pb-4">
          <CardTitle class="text-xl">{{ t('auth.loginTitle') }}</CardTitle>
          <CardDescription>{{ t('auth.loginSubtitle') }}</CardDescription>
        </CardHeader>

        <CardContent class="p-6 pt-0">
          <Alert v-if="redeemingPair" class="mb-4">
            <AlertDescription>{{ t('auth.redeemingPairHint') }}</AlertDescription>
          </Alert>

          <Alert v-if="errorMsg" variant="destructive" class="mb-4">
            <LuAlertCircle class="size-4" />
            <AlertDescription>{{ errorMsg }}</AlertDescription>
          </Alert>

          <form class="flex flex-col gap-4" @submit.prevent="onSubmit">
            <div class="flex flex-col gap-2">
              <Label for="login-username">{{ t('auth.username') }}</Label>
              <Input
                id="login-username"
                v-model="username"
                type="text"
                required
                autocomplete="username"
                :placeholder="t('auth.usernamePlaceholder')"
                :disabled="submitting"
              />
            </div>

            <div class="flex flex-col gap-2">
              <Label for="login-password">{{ t('auth.password') }}</Label>
              <div class="relative">
                <Input
                  id="login-password"
                  v-model="password"
                  :type="showPassword ? 'text' : 'password'"
                  required
                  autocomplete="current-password"
                  :placeholder="t('auth.passwordPlaceholder')"
                  :disabled="submitting"
                  class="pr-9"
                />
                <button
                  type="button"
                  :aria-label="showPassword ? t('auth.hidePassword') : t('auth.showPassword')"
                  class="absolute top-1/2 right-2 -translate-y-1/2 rounded-sm p-1 text-muted-foreground hover:text-foreground cursor-pointer"
                  @click="showPassword = !showPassword"
                >
                  <LuEyeOff v-if="showPassword" class="size-4" />
                  <LuEye v-else class="size-4" />
                </button>
              </div>
            </div>

            <Button type="submit" class="mt-1 w-full" :loading="submitting">
              {{ submitting ? t('common.loading') : t('auth.signInBtn') }}
            </Button>
          </form>
        </CardContent>
      </Card>
    </main>
  </div>
</template>
