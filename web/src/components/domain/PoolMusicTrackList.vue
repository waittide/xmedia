<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { LuCheck, LuDisc3, LuPlus, LuX } from 'vue-icons-plus/lu'
import { MdButton, MdIconButton, MediaCoverImage } from '@/components/ui'
import type { PoolTrackItemVM } from '@/sources'

defineProps<{
  items: readonly PoolTrackItemVM[]
  isTargetingSelf: boolean
  busyIds: ReadonlySet<string>
}>()

const emit = defineEmits<{
  bind: [id: string]
  unbind: [id: string]
  bindAlbum: [albumId: string]
}>()

const { t } = useI18n()

function formatDuration(secs: number): string {
  if (!Number.isFinite(secs) || secs <= 0) return '0:00'
  const m = Math.floor(secs / 60)
  const s = Math.floor(secs % 60)
  return `${m}:${String(s).padStart(2, '0')}`
}
</script>

<template>
  <div class="divide-y divide-outline-variant/25 overflow-hidden rounded-corner-xl bg-surface-container-low">
    <div
      v-for="track in items"
      :key="track.id"
      class="flex items-center gap-3 px-3.5 py-2.5 transition-colors duration-150 ease-standard hover:bg-surface-container"
    >
      <div class="h-11 w-11 shrink-0 overflow-hidden rounded-corner-sm bg-surface-container-high">
        <MediaCoverImage
          :src="track.coverUrl"
          :alt="track.title"
          aspect-class="aspect-square"
          rounded="rounded-corner-sm"
          :fallback-icon="LuDisc3"
          fallback-icon-class="h-4 w-4 text-on-surface-variant/60"
        />
      </div>

      <div class="min-w-0 flex-1">
        <p class="text-body-medium truncate font-medium text-on-surface">{{ track.title }}</p>
        <p class="text-label-medium mt-0.5 truncate text-on-surface-variant">
          {{ track.subtitle }}
        </p>
      </div>

      <span class="text-label-small hidden shrink-0 tabular-nums text-on-surface-variant sm:inline">
        {{ track.formatLabel }} · {{ formatDuration(track.durationSecs) }}
      </span>

      <div class="flex shrink-0 items-center gap-1">
        <MdButton
          v-if="track.albumId"
          variant="text"
          size="sm"
          class="hidden md:inline-flex"
          :loading="busyIds.has(`album:${track.albumId}`)"
          @click="emit('bindAlbum', track.albumId)"
        >
          {{ t('pool.bindAlbumBtn') }}
        </MdButton>

        <MdIconButton
          v-if="isTargetingSelf && track.bound"
          size="sm"
          variant="tonal"
          :icon="LuCheck"
          :loading="busyIds.has(track.id)"
          :tooltip="t('pool.unbindBtn')"
          :aria-label="`${track.title} · ${t('pool.unbindBtn')}`"
          class="group/ub hover:bg-error-container hover:text-on-error-container"
          @click="emit('unbind', track.id)"
        >
          <LuCheck class="h-4 w-4 group-hover/ub:hidden" aria-hidden="true" />
          <LuX class="hidden h-4 w-4 group-hover/ub:block" aria-hidden="true" />
        </MdIconButton>
        <MdIconButton
          v-else
          size="sm"
          variant="standard"
          :icon="LuPlus"
          :loading="busyIds.has(track.id)"
          :tooltip="t('pool.bindBtn')"
          :aria-label="`${track.title} · ${t('pool.bindBtn')}`"
          @click="emit('bind', track.id)"
        />
      </div>
    </div>
  </div>
</template>
