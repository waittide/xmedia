<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { LuCheck, LuDisc3, LuPlus, LuX } from 'vue-icons-plus/lu'
import { Button, Card, MediaCoverImage } from '@/components/ui'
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
  <Card class="divide-y divide-border overflow-hidden">
    <div
      v-for="track in items"
      :key="track.id"
      class="flex items-center gap-3 px-3.5 py-2.5 transition-colors hover:bg-muted/50"
    >
      <div class="size-10 shrink-0 overflow-hidden rounded-md border border-border bg-muted">
        <MediaCoverImage
          :src="track.coverUrl"
          :alt="track.title"
          aspect-class="aspect-square"
          rounded="rounded-md"
          :fallback-icon="LuDisc3"
          fallback-icon-class="size-4 text-muted-foreground/60"
        />
      </div>

      <div class="min-w-0 flex-1">
        <p class="truncate text-sm font-medium text-foreground">{{ track.title }}</p>
        <p class="mt-0.5 truncate text-xs text-muted-foreground">
          {{ track.subtitle }}
        </p>
      </div>

      <span class="hidden shrink-0 text-xs tabular-nums text-muted-foreground sm:inline">
        {{ track.formatLabel }} · {{ formatDuration(track.durationSecs) }}
      </span>

      <div class="flex shrink-0 items-center gap-1">
        <Button
          v-if="track.albumId"
          variant="ghost"
          size="xs"
          class="hidden md:inline-flex"
          :loading="busyIds.has(`album:${track.albumId}`)"
          @click="emit('bindAlbum', track.albumId)"
        >
          {{ t('pool.bindAlbumBtn') }}
        </Button>

        <Button
          v-if="isTargetingSelf && track.bound"
          size="icon-sm"
          variant="secondary"
          :loading="busyIds.has(track.id)"
          :title="t('pool.unbindBtn')"
          :aria-label="`${track.title} · ${t('pool.unbindBtn')}`"
          class="group/ub hover:bg-destructive/15 hover:text-destructive"
          @click="emit('unbind', track.id)"
        >
          <template v-if="!busyIds.has(track.id)">
            <LuCheck class="size-4 group-hover/ub:hidden" aria-hidden="true" />
            <LuX class="hidden size-4 group-hover/ub:block" aria-hidden="true" />
          </template>
        </Button>
        <Button
          v-else
          size="icon-sm"
          variant="ghost"
          :loading="busyIds.has(track.id)"
          :title="t('pool.bindBtn')"
          :aria-label="`${track.title} · ${t('pool.bindBtn')}`"
          @click="emit('bind', track.id)"
        >
          <LuPlus v-if="!busyIds.has(track.id)" class="size-4" aria-hidden="true" />
        </Button>
      </div>
    </div>
  </Card>
</template>
