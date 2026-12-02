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
import { Badge, Button, Card, MdEmptyState, Spinner } from '@/components/ui'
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
  <Card class="overflow-hidden">
    <div class="flex h-12 items-center justify-between gap-2.5 border-b border-border px-4">
      <div class="flex min-w-0 items-center gap-2">
        <LuCloud class="size-4 shrink-0 text-muted-foreground" />
        <h3 class="truncate text-sm font-semibold text-foreground">
          {{ sectionTitle }}
        </h3>
        <Badge variant="secondary" class="px-1.5 py-0 text-[11px] tabular-nums">
          {{ managedSources.length }}
        </Badge>
      </div>

      <Button
        size="sm"
        variant="outline"
        @click="openAddSourceDialog(embeddedProtocol ?? 'opds')"
      >
        <LuPlus class="size-3.5" />
        <span>{{ t('remote.addSourceBtn') }}</span>
      </Button>
    </div>

    <div
      v-if="initLoading"
      class="flex items-center justify-center gap-2 py-12 text-xs text-muted-foreground"
    >
      <template v-if="showInitSpinner">
        <Spinner />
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
        <Button
          size="sm"
          @click="openAddSourceDialog(embeddedProtocol ?? 'opds')"
        >
          <component
            :is="
              embeddedProtocol === 'subsonic'
                ? LuDisc3
                : embeddedProtocol === 'jellyfin'
                  ? LuClapperboard
                  : LuBookOpen
            "
            class="size-3.5"
          />
          <span>
            {{
              embeddedProtocol === 'subsonic'
                ? t('remote.subsonicAddBtn')
                : embeddedProtocol === 'jellyfin'
                  ? t('remote.jellyfinAddBtn')
                  : t('remote.opdsAddBtn')
            }}
          </span>
        </Button>
      </template>
    </MdEmptyState>

    <ul v-else class="divide-y divide-border">
      <li
        v-for="source in managedSources"
        :key="source.id"
        class="flex h-12 items-center justify-between gap-2.5 px-4 transition-colors hover:bg-muted/50"
      >
        <div class="flex min-w-0 flex-1 items-center gap-2">
          <LuBookOpen v-if="source.protocol === 'opds'" class="size-4 shrink-0 text-muted-foreground" />
          <LuClapperboard
            v-else-if="source.protocol === 'jellyfin'"
            class="size-4 shrink-0 text-muted-foreground"
          />
          <LuDisc3 v-else class="size-4 shrink-0 text-muted-foreground" />

          <button
            type="button"
            :title="source.url"
            class="min-w-0 cursor-pointer truncate text-left text-sm font-medium text-foreground transition-colors hover:underline"
            @click="openInLibrary(source)"
          >
            {{ source.name || source.url }}
          </button>

          <Badge v-if="!embeddedProtocol" variant="secondary" class="text-[10px]">
            {{
              source.protocol === 'opds'
                ? 'OPDS'
                : source.protocol === 'jellyfin'
                  ? 'Jellyfin'
                  : 'Subsonic'
            }}
          </Badge>

          <span
            v-if="source.allow_insecure_tls"
            class="inline-flex shrink-0 items-center text-muted-foreground"
            :title="t('remote.insecureBadge')"
          >
            <LuShieldAlert class="size-3.5" />
          </span>

          <Badge
            v-if="cardTestResults[source.id]"
            :variant="cardTestResults[source.id]!.ok ? 'success' : 'destructive'"
            :title="
              cardTestResults[source.id]!.ok
                ? cardTestResults[source.id]!.detail ||
                  t('remote.testOk', { latency: cardTestResults[source.id]!.latency_ms })
                : cardTestResults[source.id]!.error || t('remote.testFailed')
            "
            class="tabular-nums"
          >
            <LuCheckCircle2 v-if="cardTestResults[source.id]!.ok" class="size-3 shrink-0" />
            <LuAlertCircle v-else class="size-3 shrink-0" />
            <span v-if="cardTestResults[source.id]!.ok">
              {{ cardTestResults[source.id]!.latency_ms }}ms
            </span>
          </Badge>
        </div>

        <div class="flex shrink-0 items-center gap-0.5">
          <Button
            variant="ghost"
            size="icon-sm"
            :title="t('settings.openInLibraryBtn')"
            :aria-label="t('settings.openInLibraryBtn')"
            @click="openInLibrary(source)"
          >
            <LuExternalLink class="size-3.5" />
          </Button>

          <Button
            variant="ghost"
            size="icon-sm"
            :loading="testingSourceId === source.id"
            :title="t('remote.testBtn')"
            :aria-label="t('remote.testBtn')"
            @click="handleTestSavedSource(source)"
          >
            <LuWifi v-if="testingSourceId !== source.id" class="size-3.5" />
          </Button>

          <Button
            variant="ghost"
            size="icon-sm"
            :title="t('remote.editBtn')"
            :aria-label="t('remote.editBtn')"
            @click="openEditSourceDialog(source)"
          >
            <LuPencil class="size-3.5" />
          </Button>

          <Button
            variant="ghost"
            size="icon-sm"
            :loading="deletingSourceId === source.id"
            :title="t('common.delete')"
            :aria-label="t('common.delete')"
            class="text-muted-foreground hover:text-destructive"
            @click="handleDeleteSource(source)"
          >
            <LuTrash2 v-if="deletingSourceId !== source.id" class="size-3.5" />
          </Button>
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
  </Card>
</template>
