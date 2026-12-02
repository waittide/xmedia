<script setup lang="ts">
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
  RemoteProtocol,
  RemoteSourceSummaryDto,
  TestRemoteSourceResponse,
} from '@/api/appHost'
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

const props = withDefaults(
  defineProps<{
    open: boolean
    editingSource?: RemoteSourceSummaryDto | null
    defaultProtocol?: RemoteProtocol
    lockedProtocol?: RemoteProtocol
  }>(),
  {
    editingSource: null,
    defaultProtocol: 'opds',
    lockedProtocol: undefined,
  },
)

const emit = defineEmits<{
  close: []
  saved: [source: RemoteSourceSummaryDto]
}>()

const { t } = useI18n()
const appClientStore = useAppClientStore()
const snackbarStore = useSnackbarStore()

const protocol = ref<RemoteProtocol>('opds')
const name = ref('')
const url = ref('')
const username = ref('')
const password = ref('')
const allowInsecureTls = ref(false)
const testing = ref(false)
const saving = ref(false)
const errorMsg = ref('')
const testResult = ref<TestRemoteSourceResponse | null>(null)

const isEditing = computed(() => props.editingSource !== null)
const isBusy = computed(() => testing.value || saving.value)

const protocolOptions = computed<SegmentedOption<RemoteProtocol>[]>(() => [
  { value: 'opds', label: t('remote.protocolOpds'), icon: LuBookOpen },
  { value: 'subsonic', label: t('remote.protocolSubsonic'), icon: LuDisc3 },
  { value: 'jellyfin', label: t('remote.protocolJellyfin'), icon: LuClapperboard },
])

const urlPlaceholder = computed(() => {
  if (protocol.value === 'opds') return t('remote.urlPlaceholderOpds')
  if (protocol.value === 'jellyfin') return t('remote.urlPlaceholderJellyfin')
  return t('remote.urlPlaceholderSubsonic')
})

const passwordPlaceholder = computed(() =>
  isEditing.value && props.editingSource?.has_password
    ? t('remote.passwordKeepPlaceholder')
    : t('remote.passwordPlaceholder'),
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
    () => props.editingSource?.id,
    () => props.defaultProtocol,
    () => props.lockedProtocol,
  ],
  ([isOpen, , defProto, lockedProto]) => {
    if (!isOpen) return
    const src = props.editingSource
    errorMsg.value = ''
    testResult.value = null
    if (src) {
      protocol.value = lockedProto ?? src.protocol
      name.value = src.name
      url.value = src.url
      username.value = src.username
      password.value = ''
      allowInsecureTls.value = src.allow_insecure_tls
    } else {
      protocol.value = lockedProto ?? defProto
      name.value = ''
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
    errorMsg.value = t('remote.urlRequired')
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
    const res = await appClientStore.testSource({
      source_id: props.editingSource?.id,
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
    errorMsg.value = t('remote.urlRequired')
    return
  }
  const urlErr = validateHttpUrl(normalized)
  if (urlErr) {
    errorMsg.value = urlErr
    return
  }

  const effectiveProtocol = props.lockedProtocol ?? protocol.value
  errorMsg.value = ''
  saving.value = true
  try {
    const resolvedName = name.value.trim() || extractDefaultName(normalized)
    let saved: RemoteSourceSummaryDto
    if (props.editingSource) {
      saved = await appClientStore.updateSource(props.editingSource.id, {
        name: resolvedName,
        protocol: effectiveProtocol,
        url: normalized,
        username: username.value.trim(),
        password: password.value ? password.value : undefined,
        allow_insecure_tls: allowInsecureTls.value,
      })
      snackbarStore.show(t('remote.updatedMsg'))
    } else {
      saved = await appClientStore.createSource({
        name: resolvedName,
        protocol: effectiveProtocol,
        url: normalized,
        username: username.value.trim() || undefined,
        password: password.value || undefined,
        allow_insecure_tls: allowInsecureTls.value,
      })
      snackbarStore.show(t('remote.savedMsg'))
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
    <DialogContent :disable-close="isBusy" class="sm:max-w-lg">
      <DialogHeader>
        <DialogTitle class="flex items-center gap-2">
          <LuCloud class="size-4 text-muted-foreground" />
          <span>{{ isEditing ? t('remote.editSource') : t('remote.addSource') }}</span>
        </DialogTitle>
      </DialogHeader>

    <form id="remote-source-form" class="space-y-4 py-1" @submit.prevent="handleSubmit">
      <div
        v-if="errorMsg"
        class="text-xs flex items-start gap-2 rounded-md bg-destructive/15 px-3.5 py-2.5 font-medium text-destructive"
      >
        <LuAlertCircle class="mt-0.5 h-4 w-4 shrink-0" />
        <span class="break-all">{{ errorMsg }}</span>
      </div>

      <div>
        <label class="text-xs font-medium mb-1.5 block text-muted-foreground">
          {{ t('remote.protocolLabel') }}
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
                ? t('remote.protocolOpds')
                : lockedProtocol === 'jellyfin'
                  ? t('remote.protocolJellyfin')
                  : t('remote.protocolSubsonic')
            }}
          </span>
        </div>
        <SegmentedControl v-else :model-value="protocol" :options="protocolOptions" size="sm" full-width @update:model-value="protocol = $event as RemoteProtocol" />
      </div>

      <div>
        <label
          for="remote-source-url"
          class="text-xs font-medium mb-1.5 block text-muted-foreground"
        >
          {{ t('remote.urlLabel') }}
        </label>
        <input
          id="remote-source-url"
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
          for="remote-source-name"
          class="text-xs font-medium mb-1.5 block text-muted-foreground"
        >
          {{ t('remote.nameLabel') }}
        </label>
        <input
          id="remote-source-name"
          v-model="name"
          type="text"
          :disabled="isBusy"
          :placeholder="t('remote.namePlaceholder')"
          class="flex h-9 w-full rounded-md border border-input bg-transparent px-3 py-1 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50"
        />
      </div>

      <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div>
          <label
            for="remote-source-username"
            class="text-xs font-medium mb-1.5 block text-muted-foreground"
          >
            {{ t('remote.usernameLabel') }}
          </label>
          <input
            id="remote-source-username"
            v-model="username"
            type="text"
            autocomplete="off"
            autocapitalize="off"
            spellcheck="false"
            :disabled="isBusy"
            :placeholder="t('remote.usernamePlaceholder')"
            class="flex h-9 w-full rounded-md border border-input bg-transparent px-3 py-1 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50"
          />
        </div>

        <div>
          <label
            for="remote-source-password"
            class="text-xs font-medium mb-1.5 block text-muted-foreground"
          >
            {{ t('remote.passwordLabel') }}
          </label>
          <input
            id="remote-source-password"
            v-model="password"
            type="password"
            autocomplete="new-password"
            :disabled="isBusy"
            :placeholder="passwordPlaceholder"
            class="flex h-9 w-full rounded-md border border-input bg-transparent px-3 py-1 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50"
          />
        </div>
      </div>

      <div
        class="flex items-center justify-between gap-3 rounded-lg bg-muted px-4 py-3"
      >
        <label class="flex w-full cursor-pointer items-center justify-between gap-3 text-sm font-medium text-foreground">
          <span>{{ t('remote.allowInsecureTls') }}</span>
          <Switch v-model="allowInsecureTls" :disabled="isBusy" />
        </label>
      </div>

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
            {{ t('remote.testOk', { latency: testResult.latency_ms }) }}
            <span v-if="testResult.detail" class="ml-1.5 opacity-85">
              · {{ testResult.detail }}
            </span>
          </template>
          <template v-else>
            {{ testResult.error || t('remote.testFailed') }}
          </template>
        </span>
      </div>
    </form>

    <DialogFooter class="sm:justify-between">
        <Button
          type="button"
          variant="outline"
          size="sm"
          :disabled="isBusy || !url.trim()"
          :loading="testing"
          @click="handleTest"
        >
          <span>{{ testing ? t('remote.testingBtn') : t('remote.testBtn') }}</span>
        </Button>

        <div class="flex items-center justify-end gap-2">
          <Button type="button" variant="ghost" size="sm" :disabled="isBusy" @click="emit('close')">
            {{ t('common.cancel') }}
          </Button>
          <Button
            type="submit"
            form="remote-source-form"
            size="sm"
            :disabled="isBusy || !url.trim()"
            :loading="saving"
          >
            <span>{{ saving ? t('remote.savingBtn') : t('remote.saveBtn') }}</span>
          </Button>
        </div>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
