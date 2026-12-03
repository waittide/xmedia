<script setup lang="ts">
import { computed, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuCheck, LuLoader2, LuPlus, LuX } from 'vue-icons-plus/lu'
import { MediaCoverImage } from '@/components/ui'
import type { PoolPosterCardVM } from '@/sources'
import { aspectClassFor, aspectStyleFor, type MediaItemCardAspect } from './mediaLayout'

const props = withDefaults(
  defineProps<{
    items: readonly PoolPosterCardVM[]
    gridClass: string
    aspect?: MediaItemCardAspect
    fallbackIcon: Component
    isTargetingSelf: boolean
    busyIds: ReadonlySet<string>
  }>(),
  {
    aspect: 'poster',
  },
)

const emit = defineEmits<{
  bind: [id: string]
  unbind: [id: string]
  open: [id: string, kind?: 'movie' | 'show']
}>()

const { t } = useI18n()

const resolvedAspectClass = computed(() => aspectClassFor(props.aspect))
const resolvedAspectStyle = computed(() => aspectStyleFor(props.aspect))

function handlePrimaryClick(item: PoolPosterCardVM): void {
  if (props.busyIds.has(item.id)) return
  if (props.isTargetingSelf && item.bound) {
    emit('open', item.id, item.openKind)
  } else {
    emit('bind', item.id)
  }
}

function handleCornerAction(item: PoolPosterCardVM): void {
  if (props.busyIds.has(item.id)) return
  if (props.isTargetingSelf && item.bound) {
    emit('unbind', item.id)
  } else {
    emit('bind', item.id)
  }
}
</script>

<template>
  <div :class="gridClass">
    <article
      v-for="item in items"
      :key="item.id"
      class="group relative flex flex-col text-foreground"
    >
      <div
        class="relative overflow-hidden rounded-lg bg-muted ring-1 ring-inset ring-border/70 transition-shadow duration-200 group-hover:shadow-xs"
      >
        <MediaCoverImage
          :src="item.coverUrl"
          :alt="item.title"
          :aspect-class="resolvedAspectClass"
          :aspect-style="resolvedAspectStyle"
          rounded="rounded-lg"
          bg-class="bg-muted"
          :fallback-icon="fallbackIcon"
          fallback-icon-class="h-8 w-8 text-muted-foreground/45 sm:h-10 sm:w-10"
        >
          <span
            v-if="item.badgeText"
            class="text-[11px] font-medium pointer-events-none absolute right-1.5 bottom-1.5 rounded-sm bg-black/75 px-1.5 py-0.5 uppercase text-white"
          >
            {{ item.badgeText }}
          </span>
        </MediaCoverImage>

        <!-- Clean Top-Right Corner Bind / Unbind Status Pill (replaces bulky bottom button) -->
        <button
          type="button"
          :disabled="busyIds.has(item.id)"
          :title="isTargetingSelf && item.bound ? t('pool.unbindBtn') : t('pool.bindBtn')"
          :aria-label="
            `${item.title} · ${isTargetingSelf && item.bound ? t('pool.unbindBtn') : t('pool.bindBtn')}`
          "
          class="group/badge absolute top-1.5 right-1.5 z-20 inline-flex h-7 w-7 cursor-pointer items-center justify-center rounded-full transition-colors duration-150 disabled:cursor-not-allowed"
          :class="
            isTargetingSelf && item.bound
              ? 'bg-primary text-primary-foreground shadow-xs hover:bg-destructive hover:text-destructive-foreground'
              : 'bg-black/60 text-white backdrop-blur-xs hover:bg-primary hover:text-primary-foreground'
          "
          @click.stop="handleCornerAction(item)"
        >
          <LuLoader2 v-if="busyIds.has(item.id)" class="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
          <template v-else-if="isTargetingSelf && item.bound">
            <LuCheck class="h-3.5 w-3.5 group-hover/badge:hidden" aria-hidden="true" />
            <LuX class="hidden h-3.5 w-3.5 group-hover/badge:block" aria-hidden="true" />
          </template>
          <LuPlus v-else class="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      </div>

      <div class="mt-1.5 min-w-0">
        <button
          type="button"
          :disabled="busyIds.has(item.id)"
          class="block w-full cursor-pointer text-left outline-none after:absolute after:inset-0 after:rounded-lg focus-visible:after:outline-3 focus-visible:after:outline-offset-2 focus-visible:after:outline-secondary disabled:cursor-wait"
          @click="handlePrimaryClick(item)"
        >
          <h3
            class="text-sm line-clamp-2 font-medium leading-snug text-foreground transition-colors duration-150 group-hover:text-primary"
            :title="item.title"
          >
            {{ item.title }}
          </h3>
          <p v-if="item.subtitle" class="text-xs mt-0.5 truncate text-muted-foreground">
            {{ item.subtitle }}
          </p>
        </button>
      </div>
    </article>
  </div>
</template>
