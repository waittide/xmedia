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
  type RepositoryProtocol,
  type RepositorySummaryDto,
  type TestRepositoryResponse,
} from '@/api/appHost'
import RepositoryFormDialog from '@/components/remote/RepositoryFormDialog.vue'
import { Badge, Button, Card, MdEmptyState, Spinner } from '@/components/ui'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import { resolveLibraryRoute } from '@/components/settings/sections'
import { useAppClientStore } from '@/stores/appServers'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import type { MediaKind } from '@/types/api'
import { resolveLocalizedName } from '@/utils/localizedName'

const props = withDefaults(
  defineProps<{
    embeddedProtocol?: RepositoryProtocol
    domain?: MediaKind
  }>(),
  {
    embeddedProtocol: undefined,
    domain: undefined,
  },
)

const { t, locale } = useI18n()
const router = useRouter()
const appClientStore = useAppClientStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()

const initLoading = ref(false)
const showInitSpinner = useDelayedLoading(initLoading)
const formDialogOpen = ref(false)
const editingRepository = ref<RepositorySummaryDto | null>(null)
const formDefaultProtocol = ref<RepositoryProtocol>(props.embeddedProtocol ?? 'opds')

const testingRepositoryId = ref<string | null>(null)
const deletingRepositoryId = ref<string | null>(null)
const cardTestResults = ref<Record<string, TestRepositoryResponse>>({})

const managedRepositories = computed<RepositorySummaryDto[]>(() => {
  const list =
    props.embeddedProtocol === 'opds'
      ? appClientStore.opdsRepositories
      : props.embeddedProtocol === 'subsonic'
        ? appClientStore.subsonicRepositories
        : props.embeddedProtocol === 'jellyfin'
          ? appClientStore.jellyfinRepositories
          : appClientStore.repositories
  const currentLocale = String(locale.value)
  return [...list].sort((a, b) => {
    const nameA = resolveLocalizedName(a.name, a.localized_names, currentLocale) || a.url
    const nameB = resolveLocalizedName(b.name, b.localized_names, currentLocale) || b.url
    const diff = nameA.localeCompare(nameB, currentLocale, {
      numeric: true,
      sensitivity: 'base',
    })
    return diff !== 0 ? diff : a.id.localeCompare(b.id)
  })
})

const sectionTitle = computed(() => {
  if (props.embeddedProtocol === 'opds') return t('settings.repositoryOpdsTitle')
  if (props.embeddedProtocol === 'subsonic') return t('settings.repositorySubsonicTitle')
  if (props.embeddedProtocol === 'jellyfin') return t('settings.repositoryJellyfinTitle')
  return t('settings.repositoriesTitle')
})

function displayRepositoryName(repo: RepositorySummaryDto): string {
  return resolveLocalizedName(repo.name, repo.localized_names, String(locale.value)) || repo.url
}

function resolveTargetDomain(repo: RepositorySummaryDto): MediaKind {
  if (repo.protocol === 'subsonic') return 'music'
  if (repo.protocol === 'jellyfin') return 'video'
  if (props.domain === 'comic') return 'comic'
  return 'book'
}

function openInLibrary(repo: RepositorySummaryDto): void {
  const targetDomain = resolveTargetDomain(repo)
  void router.push(
    resolveLibraryRoute(router, targetDomain, {
      scope: 'remote',
      sourceId: repo.id,
    }),
  )
}

function openAddRepositoryDialog(protocol: RepositoryProtocol = props.embeddedProtocol ?? 'opds'): void {
  editingRepository.value = null
  formDefaultProtocol.value = protocol
  formDialogOpen.value = true
}

function openEditRepositoryDialog(repo: RepositorySummaryDto): void {
  editingRepository.value = repo
  formDefaultProtocol.value = repo.protocol
  formDialogOpen.value = true
}

async function handleTestSavedRepository(repo: RepositorySummaryDto): Promise<TestRepositoryResponse> {
  testingRepositoryId.value = repo.id
  const startedAt = performance.now()
  try {
    let result: TestRepositoryResponse
    if (repo.has_password) {
      if (repo.protocol === 'opds') {
        const feed = await appHostApi.browseOpds(repo.id)
        result = {
          ok: true,
          latency_ms: Math.max(1, Math.round(performance.now() - startedAt)),
          protocol: feed.opds_version || 'OPDS',
          detail: feed.title || feed.opds_version,
        }
      } else if (repo.protocol === 'jellyfin') {
        const res = await appHostApi.listJellyfinItems(repo.id, {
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
        const res = await appHostApi.listSubsonicAlbums(repo.id, {
          type: 'newest',
          size: 1,
          offset: 0,
        })
        result = {
          ok: true,
          latency_ms: Math.max(1, Math.round(performance.now() - startedAt)),
          protocol: 'OpenSubsonic',
          detail: `OpenSubsonic (${res.albums.length})`,
        }
      }
    } else {
      result = await appClientStore.testRepository({
        repository_id: repo.id,
        protocol: repo.protocol,
        url: repo.url,
        username: repo.username || undefined,
        allow_insecure_tls: repo.allow_insecure_tls,
      })
    }
    cardTestResults.value = { ...cardTestResults.value, [repo.id]: result }
    return result
  } catch (err) {
    const failed: TestRepositoryResponse = {
      ok: false,
      latency_ms: Math.max(1, Math.round(performance.now() - startedAt)),
      protocol: repo.protocol,
      error: err instanceof Error ? err.message : String(err),
    }
    cardTestResults.value = { ...cardTestResults.value, [repo.id]: failed }
    return failed
  } finally {
    if (testingRepositoryId.value === repo.id) {
      testingRepositoryId.value = null
    }
  }
}

async function handleRepositorySaved(repo: RepositorySummaryDto): Promise<void> {
  const result = await handleTestSavedRepository(repo)
  if (result.ok) {
    snackbarStore.show({
      message: t('settings.repositorySavedAvailableInLibrary'),
      actionLabel: t('settings.openInLibraryAction'),
      onAction: () => openInLibrary(repo),
    })
  } else {
    snackbarStore.show({
      message: t('settings.repositorySavedTestWarning', {
        error: result.error || t('repository.testFailed'),
      }),
      tone: 'error',
    })
  }
}

async function handleDeleteRepository(repo: RepositorySummaryDto): Promise<void> {
  const ok = await dialogStore.confirm({
    title: t('repository.deleteTitle'),
    message: t('repository.deleteConfirm', {
      name: displayRepositoryName(repo) || t('repository.unnamed'),
    }),
    confirmText: t('common.delete'),
    cancelText: t('common.cancel'),
    danger: true,
  })
  if (!ok) return

  deletingRepositoryId.value = repo.id
  try {
    await appClientStore.deleteRepository(repo.id)
    const nextResults = { ...cardTestResults.value }
    delete nextResults[repo.id]
    cardTestResults.value = nextResults
    snackbarStore.show(t('repository.deletedMsg'))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    deletingRepositoryId.value = null
  }
}

onMounted(async () => {
  initLoading.value = true
  try {
    await appClientStore.refreshRepositories()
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
          {{ managedRepositories.length }}
        </Badge>
      </div>

      <Button
        size="sm"
        variant="outline"
        @click="openAddRepositoryDialog(embeddedProtocol ?? 'opds')"
      >
        <LuPlus class="size-3.5" />
        <span>{{ t('repository.addRepositoryBtn') }}</span>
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
      v-else-if="managedRepositories.length === 0"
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
          ? t('repository.subsonicEmptyTitle')
          : embeddedProtocol === 'jellyfin'
            ? t('repository.jellyfinEmptyTitle')
            : t('repository.opdsEmptyTitle')
      "
      :description="
        embeddedProtocol === 'subsonic'
          ? t('repository.subsonicEmptyHint')
          : embeddedProtocol === 'jellyfin'
            ? t('repository.jellyfinEmptyHint')
            : t('repository.opdsEmptyHint')
      "
    >
      <template #action>
        <Button
          size="sm"
          @click="openAddRepositoryDialog(embeddedProtocol ?? 'opds')"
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
                ? t('repository.subsonicAddBtn')
                : embeddedProtocol === 'jellyfin'
                  ? t('repository.jellyfinAddBtn')
                  : t('repository.opdsAddBtn')
            }}
          </span>
        </Button>
      </template>
    </MdEmptyState>

    <ul v-else class="divide-y divide-border">
      <li
        v-for="repo in managedRepositories"
        :key="repo.id"
        class="flex h-12 items-center justify-between gap-2.5 px-4 transition-colors hover:bg-muted/50"
      >
        <div class="flex min-w-0 flex-1 items-center gap-2">
          <LuBookOpen v-if="repo.protocol === 'opds'" class="size-4 shrink-0 text-muted-foreground" />
          <LuClapperboard
            v-else-if="repo.protocol === 'jellyfin'"
            class="size-4 shrink-0 text-muted-foreground"
          />
          <LuDisc3 v-else class="size-4 shrink-0 text-muted-foreground" />

          <button
            type="button"
            :title="repo.url"
            class="min-w-0 cursor-pointer truncate text-left text-sm font-medium text-foreground transition-colors hover:underline"
            @click="openInLibrary(repo)"
          >
            {{ displayRepositoryName(repo) }}
          </button>

          <Badge v-if="!embeddedProtocol" variant="secondary" class="text-[10px]">
            {{
              repo.protocol === 'opds'
                ? 'OPDS'
                : repo.protocol === 'jellyfin'
                  ? 'Jellyfin'
                  : 'Subsonic'
            }}
          </Badge>

          <span
            v-if="repo.allow_insecure_tls"
            class="inline-flex shrink-0 items-center text-muted-foreground"
            :title="t('repository.insecureBadge')"
          >
            <LuShieldAlert class="size-3.5" />
          </span>

          <Badge
            v-if="cardTestResults[repo.id]"
            :variant="cardTestResults[repo.id]!.ok ? 'success' : 'destructive'"
            :title="
              cardTestResults[repo.id]!.ok
                ? cardTestResults[repo.id]!.detail ||
                  t('repository.testOk', { latency: cardTestResults[repo.id]!.latency_ms })
                : cardTestResults[repo.id]!.error || t('repository.testFailed')
            "
            class="tabular-nums"
          >
            <LuCheckCircle2 v-if="cardTestResults[repo.id]!.ok" class="size-3 shrink-0" />
            <LuAlertCircle v-else class="size-3 shrink-0" />
            <span v-if="cardTestResults[repo.id]!.ok">
              {{ cardTestResults[repo.id]!.latency_ms }}ms
            </span>
          </Badge>
        </div>

        <div class="flex shrink-0 items-center gap-0.5">
          <Button
            variant="ghost"
            size="icon-sm"
            :title="t('settings.openInLibraryBtn')"
            :aria-label="t('settings.openInLibraryBtn')"
            @click="openInLibrary(repo)"
          >
            <LuExternalLink class="size-3.5" />
          </Button>

          <Button
            variant="ghost"
            size="icon-sm"
            :loading="testingRepositoryId === repo.id"
            :title="t('repository.testBtn')"
            :aria-label="t('repository.testBtn')"
            @click="handleTestSavedRepository(repo)"
          >
            <LuWifi v-if="testingRepositoryId !== repo.id" class="size-3.5" />
          </Button>

          <Button
            variant="ghost"
            size="icon-sm"
            :title="t('repository.editBtn')"
            :aria-label="t('repository.editBtn')"
            @click="openEditRepositoryDialog(repo)"
          >
            <LuPencil class="size-3.5" />
          </Button>

          <Button
            variant="ghost"
            size="icon-sm"
            :loading="deletingRepositoryId === repo.id"
            :title="t('common.delete')"
            :aria-label="t('common.delete')"
            class="text-muted-foreground hover:text-destructive"
            @click="handleDeleteRepository(repo)"
          >
            <LuTrash2 v-if="deletingRepositoryId !== repo.id" class="size-3.5" />
          </Button>
        </div>
      </li>
    </ul>

    <RepositoryFormDialog
      :open="formDialogOpen"
      :editing-repository="editingRepository"
      :default-protocol="formDefaultProtocol"
      :locked-protocol="embeddedProtocol"
      @close="formDialogOpen = false"
      @saved="handleRepositorySaved"
    />
  </Card>
</template>
