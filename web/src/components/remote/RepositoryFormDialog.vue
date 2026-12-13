<script setup lang="ts">
import OptionalFields from '@/components/ui/OptionalFields.vue'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuAlertCircle,
  LuBookOpen,
  LuCheckCircle2,
  LuClapperboard,
  LuCloud,
  LuDisc3,
} from 'vue-icons-plus/lu'
import type {
  RepositoryProtocol,
  RepositorySummaryDto,
  TestRepositoryResponse,
} from '@/api/appHost'
import LocalizedNamesFields from '@/components/common/LocalizedNamesFields.vue'
import {
  Button,
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  SegmentedControl,
  Switch,
  type SegmentedOption,
} from '@/components/ui'
import { useAppClientStore } from '@/stores/appServers'
import { useSnackbarStore } from '@/stores/snackbar'
import { sanitizeLocalizedNames } from '@/utils/localizedName'

const props = withDefaults(
  defineProps<{
    open: boolean
    editingRepository?: RepositorySummaryDto | null
    defaultProtocol?: RepositoryProtocol
    lockedProtocol?: RepositoryProtocol
  }>(),
  {
    editingRepository: null,
    defaultProtocol: 'opds',
    lockedProtocol: undefined,
  },
)

const emit = defineEmits<{
  close: []
  saved: [repository: RepositorySummaryDto]
}>()

const { t, locale } = useI18n()
const appClientStore = useAppClientStore()
const snackbarStore = useSnackbarStore()

const protocol = ref<RepositoryProtocol>('opds')
const name = ref('')
const localizedNames = ref<Record<string, string>>({})
const url = ref('')
const username = ref('')
const password = ref('')
const allowInsecureTls = ref(false)
const testing = ref(false)
const saving = ref(false)
const errorMsg = ref('')
const testResult = ref<TestRepositoryResponse | null>(null)

const isEditing = computed(() => props.editingRepository !== null)
const isBusy = computed(() => testing.value || saving.value)

const protocolOptions = computed<SegmentedOption<RepositoryProtocol>[]>(() => [
  { value: 'opds', label: t('repository.protocolOpds'), icon: LuBookOpen },
  { value: 'subsonic', label: t('repository.protocolSubsonic'), icon: LuDisc3 },
  { value: 'jellyfin', label: t('repository.protocolJellyfin'), icon: LuClapperboard },
])

const urlPlaceholder = computed(() => {
  if (protocol.value === 'opds') return t('repository.urlPlaceholderOpds')
  if (protocol.value === 'jellyfin') return t('repository.urlPlaceholderJellyfin')
  return t('repository.urlPlaceholderSubsonic')
})

const passwordPlaceholder = computed(() =>
  isEditing.value && props.editingRepository?.has_password
    ? t('repository.passwordKeepPlaceholder')
    : t('repository.passwordPlaceholder'),
)

function normalizeUrlInput(raw: string): string {
  const trimmed = raw.trim()
  if (!trimmed) return ''
  if (/^[a-zA-Z][a-zA-Z\d+\-.]*:\/\//.test(trimmed)) {
    return trimmed
  }
  return `http://${trimmed}`
}

function validateHttpUrl(normalized: string): string | null {
  try {
    const parsed = new URL(normalized)
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
      return 'URL must start with http:// or https://'
    }
    if (!parsed.hostname) {
      return 'URL must contain a valid hostname'
    }
    return null
  } catch {
    return 'Invalid URL format'
  }
}

function extractDefaultName(raw: string): string {
  const normalized = normalizeUrlInput(raw)
  if (!normalized) return ''
  try {
    const parsed = new URL(normalized)
    return parsed.host || normalized
  } catch {
    return normalized.replace(/^https?:\/\//i, '').replace(/\/.*$/, '') || normalized
  }
}

watch(
  [
    () => props.open,
    () => props.editingRepository?.id,
    () => props.defaultProtocol,
    () => props.lockedProtocol,
  ],
  ([isOpen, , defProto, lockedProto]) => {
    if (!isOpen) return
    const repo = props.editingRepository
    errorMsg.value = ''
    testResult.value = null
    if (repo) {
      protocol.value = lockedProto ?? repo.protocol
      name.value = repo.name
      localizedNames.value = { ...(repo.localized_names ?? {}) }
      url.value = repo.url
      username.value = repo.username
      password.value = ''
      allowInsecureTls.value = repo.allow_insecure_tls
    } else {
      protocol.value = lockedProto ?? defProto
      name.value = ''
      localizedNames.value = {}
      url.value = ''
      username.value = ''
      password.value = ''
      allowInsecureTls.value = false
    }
  },
  { immediate: true },
)

watch([protocol, url, username, password, allowInsecureTls], () => {
  testResult.value = null
  if (errorMsg.value) errorMsg.value = ''
})

async function handleTest(): Promise<void> {
  const normalized = normalizeUrlInput(url.value)
  if (!normalized) {
    errorMsg.value = t('repository.urlRequired')
    return
  }
  const urlErr = validateHttpUrl(normalized)
  if (urlErr) {
    errorMsg.value = urlErr
    return
  }

  const effectiveProtocol = props.lockedProtocol ?? protocol.value
  errorMsg.value = ''
  testResult.value = null
  testing.value = true
  try {
    const res = await appClientStore.testRepository({
      repository_id: props.editingRepository?.id,
      protocol: effectiveProtocol,
      url: normalized,
      username: username.value.trim() || undefined,
      password: password.value || undefined,
      allow_insecure_tls: allowInsecureTls.value,
    })
    testResult.value = res
  } catch (err) {
    testResult.value = {
      ok: false,
      latency_ms: 0,
      protocol: effectiveProtocol,
      error: err instanceof Error ? err.message : String(err),
    }
  } finally {
    testing.value = false
  }
}

async function handleSubmit(): Promise<void> {
  const normalized = normalizeUrlInput(url.value)
  if (!normalized) {
    errorMsg.value = t('repository.urlRequired')
    return
  }
  const urlErr = validateHttpUrl(normalized)
  if (urlErr) {
    errorMsg.value = urlErr
    return
  }

  const effectiveProtocol = props.lockedProtocol ?? protocol.value
  const cleanedLocalized = sanitizeLocalizedNames(localizedNames.value)
  const fallbackFromLocalized =
    cleanedLocalized[String(locale.value)] ?? Object.values(cleanedLocalized)[0] ?? ''
  const resolvedName = name.value.trim() || fallbackFromLocalized || extractDefaultName(normalized)

  errorMsg.value = ''
  saving.value = true
  try {
    let saved: RepositorySummaryDto
    if (props.editingRepository) {
      saved = await appClientStore.updateRepository(props.editingRepository.id, {
        name: resolvedName,
        localized_names: cleanedLocalized,
        protocol: effectiveProtocol,
        url: normalized,
        username: username.value.trim(),
        password: password.value ? password.value : undefined,
        allow_insecure_tls: allowInsecureTls.value,
      })
      snackbarStore.show(t('repository.updatedMsg'))
    } else {
      saved = await appClientStore.createRepository({
        name: resolvedName,
        localized_names: cleanedLocalized,
        protocol: effectiveProtocol,
        url: normalized,
        username: username.value.trim() || undefined,
        password: password.value || undefined,
        allow_insecure_tls: allowInsecureTls.value,
      })
      snackbarStore.show(t('repository.savedMsg'))
    }
    emit('saved', saved)
    emit('close')
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <Dialog :open="open" :disable-close="isBusy" @update:open="(v: boolean) => { if (!v && !isBusy) emit('close') }">
    <DialogContent mobile-page :disable-close="isBusy" class="sm:max-w-lg">
      <DialogHeader>
        <DialogTitle class="flex items-center gap-2">
          <LuCloud class="size-4 text-muted-foreground" />
          <span>{{ isEditing ? t('repository.editRepository') : t('repository.addRepository') }}</span>
        </DialogTitle>
      </DialogHeader>

      <form id="repository-form" class="space-y-4 py-1" @submit.prevent="handleSubmit">
        <div
          v-if="errorMsg"
          class="text-xs flex items-start gap-2 rounded-md bg-destructive/15 px-3.5 py-2.5 font-medium text-destructive"
        >
          <LuAlertCircle class="mt-0.5 h-4 w-4 shrink-0" />
          <span class="break-all">{{ errorMsg }}</span>
        </div>

        <div>
          <label class="text-xs font-medium mb-1.5 block text-muted-foreground">
            {{ t('repository.protocolLabel') }}
          </label>
          <div
            v-if="lockedProtocol"
            class="text-xs font-medium inline-flex h-9 items-center gap-1.5 rounded-full bg-secondary px-3.5 text-secondary-foreground"
          >
            <LuBookOpen v-if="lockedProtocol === 'opds'" class="h-4 w-4 shrink-0" />
            <LuClapperboard v-else-if="lockedProtocol === 'jellyfin'" class="h-4 w-4 shrink-0" />
            <LuDisc3 v-else class="h-4 w-4 shrink-0" />
            <span>
              {{
                lockedProtocol === 'opds'
                  ? t('repository.protocolOpds')
                  : lockedProtocol === 'jellyfin'
                    ? t('repository.protocolJellyfin')
                    : t('repository.protocolSubsonic')
              }}
            </span>
          </div>
          <SegmentedControl
            v-else
            :model-value="protocol"
            :options="protocolOptions"
            size="sm"
            full-width
            @update:model-value="protocol = $event as RepositoryProtocol"
          />
        </div>

        <div>
          <label
            for="repository-url"
            class="text-xs font-medium mb-1.5 block text-muted-foreground"
          >
            {{ t('repository.urlLabel') }}
          </label>
          <input
            id="repository-url"
            v-model="url"
            type="text"
            inputmode="url"
            autocapitalize="off"
            spellcheck="false"
            required
            :disabled="isBusy"
            :placeholder="urlPlaceholder"
            class="flex h-9 w-full rounded-md border border-input bg-transparent px-3 py-1 font-mono text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50"
          />
        </div>

        <div>
          <label
            for="repository-name"
            class="text-xs font-medium mb-1.5 block text-muted-foreground"
          >
            {{ t('repository.nameLabel') }}
          </label>
          <input
            id="repository-name"
            v-model="name"
            type="text"
            :disabled="isBusy"
            :placeholder="t('repository.namePlaceholder')"
            class="flex h-9 w-full rounded-md border border-input bg-transparent px-3 py-1 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50"
          />
        </div>

        <LocalizedNamesFields
          v-model="localizedNames"
          :disabled="isBusy"
          id-prefix="repository-localized-name"
        />

        <OptionalFields :label="t('settings.repoAuth')" :summary="username">
          <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div>
              <label
                for="repository-username"
                class="text-xs font-medium mb-1.5 block text-muted-foreground"
              >
                {{ t('repository.usernameLabel') }}
              </label>
              <input
                id="repository-username"
                v-model="username"
                type="text"
                autocomplete="off"
                autocapitalize="off"
                spellcheck="false"
                :disabled="isBusy"
                :placeholder="t('repository.usernamePlaceholder')"
                class="flex h-9 w-full rounded-md border border-input bg-transparent px-3 py-1 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50"
              />
            </div>

            <div>
              <label
                for="repository-password"
                class="text-xs font-medium mb-1.5 block text-muted-foreground"
              >
                {{ t('repository.passwordLabel') }}
              </label>
              <input
                id="repository-password"
                v-model="password"
                type="password"
                autocomplete="new-password"
                :disabled="isBusy"
                :placeholder="passwordPlaceholder"
                class="flex h-9 w-full rounded-md border border-input bg-transparent px-3 py-1 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50"
              />
            </div>
          </div>

          <div class="flex items-center justify-between gap-3 rounded-lg bg-muted px-4 py-3">
            <label class="flex w-full cursor-pointer items-center justify-between gap-3 text-sm font-medium text-foreground">
              <span>{{ t('repository.allowInsecureTls') }}</span>
              <Switch v-model="allowInsecureTls" :disabled="isBusy" />
            </label>
          </div>
        </OptionalFields>

        <div
          v-if="testResult"
          class="text-xs flex items-center gap-2 rounded-md px-3.5 py-2.5 font-medium"
          :class="
            testResult.ok
              ? 'bg-success/15 text-success'
              : 'bg-destructive/15 text-destructive'
          "
        >
          <LuCheckCircle2 v-if="testResult.ok" class="h-4 w-4 shrink-0" />
          <LuAlertCircle v-else class="h-4 w-4 shrink-0" />
          <span class="min-w-0 flex-1 break-all">
            <template v-if="testResult.ok">
              {{ t('repository.testOk', { latency: testResult.latency_ms }) }}
              <span v-if="testResult.detail" class="ml-1.5 opacity-85">
                · {{ testResult.detail }}
              </span>
            </template>
            <template v-else>
              {{ testResult.error || t('repository.testFailed') }}
            </template>
          </span>
        </div>
      </form>

      <DialogFooter class="justify-between sm:justify-between">
        <Button
          type="button"
          variant="outline"
          size="sm"
          :disabled="isBusy || !url.trim()"
          :loading="testing"
          @click="handleTest"
        >
          <span>{{ testing ? t('repository.testingBtn') : t('repository.testBtn') }}</span>
        </Button>

        <div class="flex min-w-0 flex-wrap items-center justify-end gap-2">
          <Button type="button" variant="ghost" size="sm" :disabled="isBusy" @click="emit('close')">
            {{ t('common.cancel') }}
          </Button>
          <Button
            type="submit"
            form="repository-form"
            size="sm"
            :disabled="isBusy || !url.trim()"
            :loading="saving"
          >
            <span>{{ saving ? t('repository.savingBtn') : t('repository.saveBtn') }}</span>
          </Button>
        </div>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
