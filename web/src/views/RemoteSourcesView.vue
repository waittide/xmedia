<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  LuAlertCircle,
  LuBookOpen,
  LuCheckCircle2,
  LuClapperboard,
  LuCloud,
  LuDisc3,
  LuExternalLink,
  LuLoader2,
  LuPencil,
  LuPlus,
  LuShieldAlert,
  LuTrash2,
  LuWifi,
} from 'vue-icons-plus/lu'
import {
  appHostApi,
  type RemoteProtocol,
  type RemoteSourceSummaryDto,
  type TestRemoteSourceResponse,
} from '@/api/appHost'
import RemoteSourceFormDialog from '@/components/remote/RemoteSourceFormDialog.vue'
import { MdButton, MdCard, MdEmptyState, MdIconButton } from '@/components/ui'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import { resolveLibraryRoute } from '@/components/settings/sections'
import { useAppClientStore } from '@/stores/appServers'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import type { MediaKind } from '@/types/api'

const props = withDefaults(
  defineProps<{
    embeddedProtocol?: RemoteProtocol
    domain?: MediaKind
  }>(),
  {
    embeddedProtocol: undefined,
    domain: undefined,
  },
)

const { t } = useI18n()
const router = useRouter()
const appClientStore = useAppClientStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()

const initLoading = ref(false)
const showInitSpinner = useDelayedLoading(initLoading)
const formDialogOpen = ref(false)
const editingSource = ref<RemoteSourceSummaryDto | null>(null)
const formDefaultProtocol = ref<RemoteProtocol>(props.embeddedProtocol ?? 'opds')

const testingSourceId = ref<string | null>(null)
const deletingSourceId = ref<string | null>(null)
const cardTestResults = ref<Record<string, TestRemoteSourceResponse>>({})

const managedSources = computed<RemoteSourceSummaryDto[]>(() => {
  if (props.embeddedProtocol === 'opds') return appClientStore.opdsSources
  if (props.embeddedProtocol === 'subsonic') return appClientStore.subsonicSources
  if (props.embeddedProtocol === 'jellyfin') return appClientStore.jellyfinSources
  return appClientStore.remoteSources
})

const sectionTitle = computed(() => {
  if (props.embeddedProtocol === 'opds') return t('settings.remoteOpdsTitle')
  if (props.embeddedProtocol === 'subsonic') return t('settings.remoteSubsonicTitle')
  if (props.embeddedProtocol === 'jellyfin') return t('settings.remoteJellyfinTitle')
  return t('settings.remoteServersTitle')
})

function resolveTargetDomain(source: RemoteSourceSummaryDto): MediaKind {
  if (source.protocol === 'subsonic') return 'music'
  if (source.protocol === 'jellyfin') return 'video'
  if (props.domain === 'comic') return 'comic'
  return 'book'
}

function openInLibrary(source: RemoteSourceSummaryDto): void {
  const targetDomain = resolveTargetDomain(source)
  void router.push(
    resolveLibraryRoute(router, targetDomain, {
      scope: 'remote',
      sourceId: source.id,
    }),
  )
}

function openAddSourceDialog(protocol: RemoteProtocol = props.embeddedProtocol ?? 'opds'): void {
  editingSource.value = null
  formDefaultProtocol.value = protocol
  formDialogOpen.value = true
}

function openEditSourceDialog(source: RemoteSourceSummaryDto): void {
  editingSource.value = source
  formDefaultProtocol.value = source.protocol
  formDialogOpen.value = true
}

async function handleTestSavedSource(source: RemoteSourceSummaryDto): Promise<TestRemoteSourceResponse> {
  testingSourceId.value = source.id
  const startedAt = performance.now()
  try {
    let result: TestRemoteSourceResponse
    if (source.has_password) {
      if (source.protocol === 'opds') {
        const feed = await appHostApi.browseOpds(source.id)
        result = {
          ok: true,
          latency_ms: Math.max(1, Math.round(performance.now() - startedAt)),
          protocol: feed.opds_version || 'OPDS',
          detail: feed.title || feed.opds_version,
        }
      } else if (source.protocol === 'jellyfin') {
        const res = await appHostApi.listJellyfinItems(source.id, {
          limit: 1,
          offset: 0,
        })
        result = {
          ok: true,
          latency_ms: Math.max(1, Math.round(performance.now() - startedAt)),
          protocol: 'Jellyfin',
          detail: `Jellyfin (${res.total})`,
        }
      } else {
        const res = await appHostApi.listSubsonicAlbums(source.id, {
          type: 'newest',
          size: 1,
          offset: 0,
        })
        result = {
          ok: true,
          latency_ms: Math.max(1, Math.round(performance.now() - startedAt)),
          protocol: 'OpenSubsonic',
          detail: res.albums.length > 0 ? res.albums[0]!.name : 'OpenSubsonic',
        }
      }
    } else {
      result = await appClientStore.testSource({
        source_id: source.id,
        protocol: source.protocol,
        url: source.url,
        username: source.username || undefined,
        allow_insecure_tls: source.allow_insecure_tls,
      })
    }
    cardTestResults.value = { ...cardTestResults.value, [source.id]: result }
    return result
  } catch (err) {
    const failed: TestRemoteSourceResponse = {
      ok: false,
      latency_ms: Math.max(1, Math.round(performance.now() - startedAt)),
      protocol: source.protocol,
      error: err instanceof Error ? err.message : String(err),
    }
    cardTestResults.value = { ...cardTestResults.value, [source.id]: failed }
    return failed
  } finally {
    if (testingSourceId.value === source.id) {
      testingSourceId.value = null
    }
  }
}

async function handleSourceSaved(source: RemoteSourceSummaryDto): Promise<void> {
  const result = await handleTestSavedSource(source)
  if (result.ok) {
    snackbarStore.show({
      message: t('settings.remoteSavedAvailableInLibrary'),
      actionLabel: t('settings.openInLibraryAction'),
      onAction: () => openInLibrary(source),
    })
  } else {
    snackbarStore.show({
      message: t('settings.remoteSavedTestWarning', {
        error: result.error || t('remote.testFailed'),
      }),
      tone: 'error',
    })
  }
}

async function handleDeleteSource(source: RemoteSourceSummaryDto): Promise<void> {
  const ok = await dialogStore.confirm({
    title: t('remote.deleteTitle'),
    message: t('remote.deleteConfirm', { name: source.name || t('remote.unnamed') }),
    confirmText: t('common.delete'),
    cancelText: t('common.cancel'),
    danger: true,
  })
  if (!ok) return

  deletingSourceId.value = source.id
  try {
    await appClientStore.deleteSource(source.id)
    const nextResults = { ...cardTestResults.value }
    delete nextResults[source.id]
    cardTestResults.value = nextResults
    snackbarStore.show(t('remote.deletedMsg'))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    deletingSourceId.value = null
  }
}

onMounted(async () => {
  initLoading.value = true
  try {
    await appClientStore.refreshSources()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    initLoading.value = false
  }
})
</script>

<template>
  <MdCard variant="tonal" padding="none" class="overflow-hidden">
    <div class="flex h-12 items-center justify-between gap-2.5 border-b border-on-surface/6 px-4">
      <div class="flex min-w-0 items-center gap-2">
        <LuCloud class="h-4 w-4 shrink-0 text-primary" />
        <h3 class="text-body-large truncate font-medium text-on-surface">
          {{ sectionTitle }}
        </h3>
        <span
          class="text-label-small shrink-0 rounded-corner-full bg-surface-container-high px-2 py-0.5 tabular-nums text-on-surface-variant"
        >
          {{ managedSources.length }}
        </span>
      </div>

      <MdButton
        size="sm"
        variant="tonal"
        :icon="LuPlus"
        @click="openAddSourceDialog(embeddedProtocol ?? 'opds')"
      >
        {{ t('remote.addSourceBtn') }}
      </MdButton>
    </div>

    <div
      v-if="initLoading"
      class="text-body-small flex items-center justify-center gap-2 py-12 text-on-surface-variant"
    >
      <template v-if="showInitSpinner">
        <LuLoader2 class="h-4 w-4 animate-spin" />
        <span>{{ t('common.loading') }}</span>
      </template>
    </div>

    <MdEmptyState
      v-else-if="managedSources.length === 0"
      compact
      :icon="
        embeddedProtocol === 'subsonic'
          ? LuDisc3
          : embeddedProtocol === 'jellyfin'
            ? LuClapperboard
            : LuBookOpen
      "
      :title="
        embeddedProtocol === 'subsonic'
          ? t('remote.subsonicEmptySourcesTitle')
          : embeddedProtocol === 'jellyfin'
            ? t('remote.jellyfinEmptySourcesTitle')
            : t('remote.opdsEmptySourcesTitle')
      "
      :description="
        embeddedProtocol === 'subsonic'
          ? t('remote.subsonicEmptySourcesHint')
          : embeddedProtocol === 'jellyfin'
            ? t('remote.jellyfinEmptySourcesHint')
            : t('remote.opdsEmptySourcesHint')
      "
    >
      <template #action>
        <MdButton
          size="sm"
          variant="filled"
          :icon="
            embeddedProtocol === 'subsonic'
              ? LuDisc3
              : embeddedProtocol === 'jellyfin'
                ? LuClapperboard
                : LuBookOpen
          "
          @click="openAddSourceDialog(embeddedProtocol ?? 'opds')"
        >
          {{
            embeddedProtocol === 'subsonic'
              ? t('remote.subsonicAddBtn')
              : embeddedProtocol === 'jellyfin'
                ? t('remote.jellyfinAddBtn')
                : t('remote.opdsAddBtn')
          }}
        </MdButton>
      </template>
    </MdEmptyState>

    <ul v-else class="divide-y divide-on-surface/6">
      <li
        v-for="source in managedSources"
        :key="source.id"
        class="flex h-12 items-center justify-between gap-2.5 px-4 transition-colors hover:bg-surface-container"
      >
        <div class="flex min-w-0 flex-1 items-center gap-2">
          <LuBookOpen v-if="source.protocol === 'opds'" class="h-4 w-4 shrink-0 text-primary" />
          <LuClapperboard
            v-else-if="source.protocol === 'jellyfin'"
            class="h-4 w-4 shrink-0 text-primary"
          />
          <LuDisc3 v-else class="h-4 w-4 shrink-0 text-primary" />

          <button
            type="button"
            :title="source.url"
            class="text-body-medium min-w-0 cursor-pointer truncate text-left font-medium text-on-surface transition-colors hover:text-primary"
            @click="openInLibrary(source)"
          >
            {{ source.name || source.url }}
          </button>

          <span
            v-if="!embeddedProtocol"
            class="text-label-small shrink-0 rounded-corner-full bg-surface-container-high px-2 py-0.5 text-on-surface-variant"
          >
            {{
              source.protocol === 'opds'
                ? 'OPDS'
                : source.protocol === 'jellyfin'
                  ? 'Jellyfin'
                  : 'Subsonic'
            }}
          </span>

          <span
            v-if="source.allow_insecure_tls"
            class="inline-flex shrink-0 items-center text-on-surface-variant"
            :title="t('remote.insecureBadge')"
          >
            <LuShieldAlert class="h-3.5 w-3.5" />
          </span>

          <!-- Compact single-line connection test badge -->
          <span
            v-if="cardTestResults[source.id]"
            :title="
              cardTestResults[source.id]!.ok
                ? cardTestResults[source.id]!.detail ||
                  t('remote.testOk', { latency: cardTestResults[source.id]!.latency_ms })
                : cardTestResults[source.id]!.error || t('remote.testFailed')
            "
            class="text-label-small inline-flex shrink-0 items-center gap-1 rounded-corner-full px-2 py-0.5 tabular-nums"
            :class="
              cardTestResults[source.id]!.ok
                ? 'bg-success-container text-on-success-container'
                : 'bg-error-container text-on-error-container'
            "
          >
            <LuCheckCircle2 v-if="cardTestResults[source.id]!.ok" class="h-3 w-3 shrink-0" />
            <LuAlertCircle v-else class="h-3 w-3 shrink-0" />
            <span v-if="cardTestResults[source.id]!.ok">
              {{ cardTestResults[source.id]!.latency_ms }}ms
            </span>
          </span>
        </div>

        <div class="flex shrink-0 items-center gap-0.5">
          <MdIconButton
            size="sm"
            :icon="LuExternalLink"
            :tooltip="t('settings.openInLibraryBtn')"
            :aria-label="t('settings.openInLibraryBtn')"
            @click="openInLibrary(source)"
          />

          <MdIconButton
            size="sm"
            :icon="LuWifi"
            :loading="testingSourceId === source.id"
            :tooltip="t('remote.testBtn')"
            :aria-label="t('remote.testBtn')"
            @click="handleTestSavedSource(source)"
          />

          <MdIconButton
            size="sm"
            :icon="LuPencil"
            :tooltip="t('remote.editBtn')"
            :aria-label="t('remote.editBtn')"
            @click="openEditSourceDialog(source)"
          />

          <MdIconButton
            size="sm"
            :icon="LuTrash2"
            :loading="deletingSourceId === source.id"
            :tooltip="t('common.delete')"
            :aria-label="t('common.delete')"
            class="hover:text-error"
            @click="handleDeleteSource(source)"
          />
        </div>
      </li>
    </ul>

    <RemoteSourceFormDialog
      :open="formDialogOpen"
      :editing-source="editingSource"
      :default-protocol="formDefaultProtocol"
      :locked-protocol="embeddedProtocol"
      @close="formDialogOpen = false"
      @saved="handleSourceSaved"
    />
  </MdCard>
</template>
