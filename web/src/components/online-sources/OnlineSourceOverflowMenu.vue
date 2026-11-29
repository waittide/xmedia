<script setup lang="ts" generic="S extends OnlineSourceSummaryDto">
import { useI18n } from 'vue-i18n'
import {
  LuArrowDownToLine,
  LuArrowUpToLine,
  LuDownload,
  LuFlaskConical,
  LuKeyRound,
  LuPencil,
  LuSearch,
  LuTrash2,
} from 'vue-icons-plus/lu'
import { MdMenu, MdMenuItem } from '@/components/ui'
import { hasSourceAuthOrSettings, type OnlineSourceSummaryDto } from './types'

withDefaults(
  defineProps<{
    source: S | null
    pos: { top: number; left: number }
    exportUrl: string
    allowPin?: boolean
    allowEdit?: boolean
    allowSearch?: boolean
    allowDebug?: boolean
  }>(),
  {
    allowPin: true,
    allowEdit: true,
    allowSearch: true,
    allowDebug: true,
  },
)

const emit = defineEmits<{
  close: []
  pin: [source: S, position: 'top' | 'bottom']
  login: [source: S]
  edit: [source: S]
  search: [source: S]
  debug: [source: S]
  delete: [source: S]
}>()

const { t } = useI18n()
</script>

<template>
  <MdMenu
    :open="Boolean(source)"
    :anchor-pos="pos"
    :min-width="168"
    :aria-label="source?.name"
    @close="emit('close')"
  >
    <template v-if="source">
      <MdMenuItem
        v-if="allowPin"
        :icon="LuArrowUpToLine"
        :label="t('onlineSources.menu.pinTop')"
        @select="emit('pin', source, 'top')"
      />

      <MdMenuItem
        v-if="allowPin"
        :icon="LuArrowDownToLine"
        :label="t('onlineSources.menu.pinBottom')"
        @select="emit('pin', source, 'bottom')"
      />

      <MdMenuItem
        v-if="hasSourceAuthOrSettings(source)"
        :icon="LuKeyRound"
        :label="t('onlineSources.menu.login')"
        @select="emit('login', source)"
      />

      <MdMenuItem
        v-if="allowEdit"
        :icon="LuPencil"
        :label="t('onlineSources.menu.edit')"
        @select="emit('edit', source)"
      />

      <MdMenuItem
        v-if="allowSearch"
        :icon="LuSearch"
        :label="t('onlineSources.menu.search')"
        @select="emit('search', source)"
      />

      <MdMenuItem
        v-if="allowDebug"
        :icon="LuFlaskConical"
        :label="t('onlineSources.menu.debug')"
        @select="emit('debug', source)"
      />

      <MdMenuItem
        :icon="LuDownload"
        :label="t('onlineSources.menu.exportJs')"
        :href="exportUrl"
        :download="`${source.name}.js`"
      />

      <div class="my-1.5 border-t border-on-surface/8" />

      <MdMenuItem
        :icon="LuTrash2"
        :label="t('onlineSources.menu.delete')"
        destructive
        @select="emit('delete', source)"
      />
    </template>
  </MdMenu>
</template>
