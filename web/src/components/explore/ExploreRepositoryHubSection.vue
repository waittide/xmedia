<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuChevronRight, LuCloud, LuLibrary } from 'vue-icons-plus/lu'
import type { RepositoryProtocol, RepositorySummaryDto } from '@/api/appHost'
import { Badge, Button } from '@/components/ui'
import type { CoreLibraryDto } from '@/types/api'
import {
  resolveLocalizedName,
  sortExploreRepositories,
  type RepositorySourceType,
} from '@/utils/localizedName'

interface ExploreRepositoryRow {
  key: string
  type: RepositorySourceType
  id: string
  name: string
  subtitle: string
}

const props = withDefaults(
  defineProps<{
    localRepositories: readonly CoreLibraryDto[]
    remoteRepositories: readonly RepositorySummaryDto[]
    repositoryProtocol?: RepositoryProtocol | null
    isStandaloneApp: boolean
    exploreOnly?: boolean
  }>(),
  {
    repositoryProtocol: null,
    exploreOnly: false,
  },
)

const emit = defineEmits<{
  'enter-local-repository': [libraryId: string | null]
  'enter-remote-repository': [repositoryId: string | null]
  'manage-repositories': []
}>()

const { t, locale } = useI18n()

const sortedRepositories = computed<ExploreRepositoryRow[]>(() => {
  const currentLocale = String(locale.value)
  const items: ExploreRepositoryRow[] = []

  for (const lib of props.localRepositories) {
    items.push({
      key: `local-${lib.id}`,
      type: 'local',
      id: lib.id,
      name: resolveLocalizedName(lib.name, lib.localized_names, currentLocale),
      subtitle: t('admin.itemsCountBadge', { count: lib.item_count }),
    })
  }

  for (const repo of props.remoteRepositories) {
    items.push({
      key: `remote-${repo.id}`,
      type: 'remote',
      id: repo.id,
      name: resolveLocalizedName(repo.name, repo.localized_names, currentLocale) || repo.url,
      subtitle: `${repo.protocol.toUpperCase()} · ${repo.url}`,
    })
  }

  return sortExploreRepositories(items, currentLocale)
})

function handleRowClick(row: ExploreRepositoryRow): void {
  if (row.type === 'local') {
    emit('enter-local-repository', row.id)
  } else {
    emit('enter-remote-repository', row.id)
  }
}
</script>

<template>
  <section class="flex flex-col gap-2.5">
    <div class="flex min-h-9 items-center justify-between gap-2 px-1">
      <div class="flex min-w-0 items-baseline gap-2">
        <h2 class="text-xs font-medium shrink-0 text-primary">
          {{ t('domainUi.exploreRepositoriesSectionTitle') }}
          <span v-if="sortedRepositories.length > 0" class="tabular-nums opacity-75">
            ({{ sortedRepositories.length }})
          </span>
        </h2>
      </div>

      <div class="flex shrink-0 items-center gap-1.5">
        <Button
          v-if="!exploreOnly && isStandaloneApp && repositoryProtocol"
          variant="ghost"
          size="sm"
          @click="emit('manage-repositories')"
        >
          {{ t('common.manage') }}
        </Button>
      </div>
    </div>

    <div class="overflow-hidden rounded-lg bg-card">
      <button
        v-for="(row, idx) in sortedRepositories"
        :key="row.key"
        type="button"
        class="flex min-h-13 w-full cursor-pointer items-center gap-3 border-b px-4 py-2.5 text-left transition-colors hover:bg-muted"
        :class="[
          idx === 0 ? 'rounded-t-lg' : '',
          idx === sortedRepositories.length - 1
            ? 'rounded-b-lg border-transparent'
            : 'border-border',
        ]"
        @click="handleRowClick(row)"
      >
        <span
          class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full"
          :class="
            row.type === 'local'
              ? 'bg-secondary/70 text-secondary-foreground'
              : 'bg-muted text-primary'
          "
        >
          <LuLibrary v-if="row.type === 'local'" class="h-4.5 w-4.5" aria-hidden="true" />
          <LuCloud v-else class="h-4.5 w-4.5" aria-hidden="true" />
        </span>
        <span class="min-w-0 flex-1">
          <span class="flex items-center gap-1.5">
            <span class="text-sm font-medium truncate text-foreground">
              {{ row.name }}
            </span>
            <Badge
              :variant="row.type === 'local' ? 'secondary' : 'outline'"
              class="shrink-0 px-1.5 py-0 text-[10px] font-medium"
            >
              {{
                row.type === 'local'
                  ? t('domainUi.repositorySourceLocal')
                  : t('domainUi.repositorySourceRemote')
              }}
            </Badge>
          </span>
          <span class="text-xs block truncate text-muted-foreground">
            {{ row.subtitle }}
          </span>
        </span>
        <LuChevronRight class="h-4 w-4 shrink-0 text-muted-foreground" aria-hidden="true" />
      </button>
    </div>
  </section>
</template>
