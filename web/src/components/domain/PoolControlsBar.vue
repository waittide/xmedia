<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { LuDatabase, LuFolderPlus, LuLibrary, LuUserCheck } from 'vue-icons-plus/lu'
import { Button, SimpleSelect, type SelectOption } from '@/components/ui'
import type { CoreLibraryDto } from '@/types/api'
import { resolveLocalizedName } from '@/utils/localizedName'

withDefaults(
  defineProps<{
    libraries: readonly CoreLibraryDto[]
    selectedLibraryId: string | null
    hideLibrarySelector?: boolean
    isAdmin: boolean
    userSelectOptions: readonly SelectOption[]
    targetUserId: string
    visibleUnboundCount: number
    batchBusy: boolean
  }>(),
  {
    hideLibrarySelector: false,
  },
)

const emit = defineEmits<{
  'select-library': [id: string | null]
  'update:targetUserId': [userId: string]
  'bind-library': []
  'bind-visible': []
}>()

const { t, locale } = useI18n()
</script>

<template>
  <div
    v-if="!hideLibrarySelector || (isAdmin && userSelectOptions.length > 1) || selectedLibraryId || visibleUnboundCount > 0"
    class="flex flex-wrap items-center justify-between gap-2.5"
  >
    <div
      v-if="!hideLibrarySelector"
      role="group"
      :aria-label="t('pool.allLibraries')"
      class="no-scrollbar flex min-w-0 flex-1 items-center gap-1.5 overflow-x-auto overflow-y-hidden py-0.5"
    >
      <Button
        size="xs"
        :variant="selectedLibraryId === null ? 'default' : 'outline'"
        @click="emit('select-library', null)"
      >
        <LuDatabase class="size-3.5" />
        <span>{{ t('pool.allLibraries') }}</span>
      </Button>
      <Button
        v-for="lib in libraries"
        :key="lib.id"
        size="xs"
        :variant="selectedLibraryId === lib.id ? 'default' : 'outline'"
        @click="emit('select-library', lib.id)"
      >
        <LuLibrary class="size-3.5" />
        <span>{{ resolveLocalizedName(lib.name, lib.localized_names, String(locale)) }} ({{ lib.item_count }})</span>
      </Button>
    </div>

    <div class="flex shrink-0 flex-wrap items-center gap-2">
      <div v-if="isAdmin && userSelectOptions.length > 1" class="flex items-center gap-1.5">
        <LuUserCheck class="size-4 text-muted-foreground" aria-hidden="true" />
        <SimpleSelect
          :model-value="targetUserId"
          :options="userSelectOptions as SelectOption[]"
          size="sm"
          :placeholder="t('pool.assignTargetLabel')"
          :aria-label="t('pool.assignTargetLabel')"
          class="w-36"
          @update:model-value="emit('update:targetUserId', $event)"
        />
      </div>

      <Button
        v-if="selectedLibraryId"
        variant="secondary"
        size="sm"
        :loading="batchBusy"
        @click="emit('bind-library')"
      >
        <LuFolderPlus v-if="!batchBusy" class="size-3.5" />
        <span>{{ t('pool.bindLibraryBtn') }}</span>
      </Button>
      <Button
        v-else-if="visibleUnboundCount > 0"
        variant="secondary"
        size="sm"
        :loading="batchBusy"
        @click="emit('bind-visible')"
      >
        <LuFolderPlus v-if="!batchBusy" class="size-3.5" />
        <span>{{ t('pool.bindAllVisibleBtn') }}</span>
      </Button>
    </div>
  </div>
</template>
