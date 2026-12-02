<script setup lang="ts">
import { computed, ref, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import { RouterLink, useRouter, type RouteLocationRaw } from 'vue-router'
import {
  LuAlertTriangle,
  LuCopy,
  LuExternalLink,
  LuMoreVertical,
  LuPlay,
} from 'vue-icons-plus/lu'
import {
  ActionBottomSheet,
  MdIconButton,
  MdLinearProgress,
  MdMenu,
  MediaCoverImage,
  type ActionSheetItem,
} from '@/components/ui'
import { useLongPress } from '@/composables/useLongPress'
import { useSnackbarStore } from '@/stores/snackbar'
import { isAvailabilityBlocked, type MediaItemVM } from '@/sources'
import {
  aspectClassFor,
  resolveDomainIcon,
  type MediaItemCardAspect,
  type MediaItemCardLayout,
  type MediaItemCoverStyle,
} from './mediaLayout'

export type { MediaItemCardAspect, MediaItemCardLayout, MediaItemCoverStyle }

const props = withDefaults(
  defineProps<{
    item: MediaItemVM
    aspect?: MediaItemCardAspect
    layout?: MediaItemCardLayout
    coverStyle?: MediaItemCoverStyle
    fallbackIcon?: Component
    /** Show source origin chip below subtitle. Defaults to auto-showing for non-local items. */
    showSourceBadge?: boolean
    /** Single optional duration/length pill placed at cover bottom-right (e.g. video duration). */
    durationLabel?: string
    /** Prefer `item.playTo` when available and not availability-blocked (e.g. Continue rail). */
    preferPlayRoute?: boolean
    /** Force button rendering instead of RouterLink (e.g. custom click behavior). */
    asButton?: boolean
    disabled?: boolean
  }>(),
  {
    aspect: 'poster',
    layout: 'vertical',
    coverStyle: 'plain',
    fallbackIcon: undefined,
    showSourceBadge: undefined,
    durationLabel: '',
    preferPlayRoute: false,
    asButton: false,
    disabled: false,
  },
)

const emit = defineEmits<{
  select: [item: MediaItemVM]
}>()

const { t } = useI18n()
const router = useRouter()
const snackbarStore = useSnackbarStore()
const contextSheetOpen = ref(false)

const isBlocked = computed(
  () => Boolean(props.item.badge?.blocked) || isAvailabilityBlocked(props.item.badge?.availability),
)

const blockedLabel = computed(() => {
  if (!isBlocked.value) return ''
  if (props.item.badge?.availability === 'source_missing') {
    return t('common.sourceMissing')
  }
  return t('common.sourceDisabled')
})

const resolvedTo = computed<RouteLocationRaw | undefined>(() => {
  if (props.asButton || props.disabled) return undefined
  if (props.preferPlayRoute && props.item.playTo && !isBlocked.value) {
    return props.item.playTo
  }
  return props.item.to
})

const resolvedFallbackIcon = computed<Component>(() =>
  resolveDomainIcon(props.item.ref.domain, props.fallbackIcon),
)

const aspectClass = computed(() => aspectClassFor(props.aspect))

const horizontalCoverClass = computed(() => {
  switch (props.aspect) {
    case 'square':
      return 'h-16 w-16'
    case 'video':
      return 'h-16 w-28'
    case 'poster':
    default:
      return 'h-20 w-14'
  }
})

const coverEffectClass = computed(() => {
  if (props.layout === 'horizontal') return ''
  if (props.coverStyle === 'book') return 'book-shadow'
  if (props.coverStyle === 'album') return 'album-shadow'
  return ''
})

const progressPercent = computed<number | null>(() => {
  const raw = props.item.badge?.progressPercent
  if (raw === undefined || raw === null || !Number.isFinite(raw) || raw <= 0) return null
  return Math.min(100, Math.max(1, Math.round(raw)))
})

const sourceBadgeText = computed(() => {
  const explicit = props.showSourceBadge
  const label = props.item.badge?.source?.trim() || ''
  if (!label) return ''
  if (explicit === false) return ''
  if (explicit === true) return label
  return props.item.ref.scope !== 'local' ? label : ''
})

const moreAriaLabel = computed(() => t('common.moreActions'))

const longPress = useLongPress(
  () => {
    contextSheetOpen.value = true
  },
  {
    disabled: () => props.disabled,
  },
)

const contextSheetItems = computed<ActionSheetItem[]>(() => {
  const items: ActionSheetItem[] = []
  if (props.item.to) {
    items.push({
      id: 'open-detail',
      label: t('common.viewDetails'),
      icon: LuExternalLink,
      onSelect: () => {
        if (props.asButton) {
          emit('select', props.item)
        } else if (props.item.to) {
          void router.push(props.item.to)
        }
      },
    })
  } else {
    items.push({
      id: 'select-item',
      label: t('common.open'),
      icon: LuExternalLink,
      onSelect: () => emit('select', props.item),
    })
  }
  if (props.item.playTo && !isBlocked.value) {
    items.push({
      id: 'open-play',
      label:
        props.item.ref.domain === 'book' || props.item.ref.domain === 'comic'
          ? t('common.startReading')
          : t('common.playNow'),
      icon: LuPlay,
      onSelect: () => {
        if (props.item.playTo) {
          void router.push(props.item.playTo)
        }
      },
    })
  }
  items.push({
    id: 'copy-title',
    label: t('common.copyTitle'),
    icon: LuCopy,
    dividerBefore: true,
    onSelect: () => {
      if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
        void navigator.clipboard.writeText(props.item.title).then(() => {
          snackbarStore.show(t('common.copied'))
        })
      }
    },
  })
  return items
})

function onPrimaryClick(ev: MouseEvent): void {
  if (longPress.consumeSuppressedClick(ev)) return
  if (props.disabled) return
  emit('select', props.item)
}
</script>

<template>
  <!-- Horizontal Continue / Compact Row Card -->
  <article
    v-if="layout === 'horizontal'"
    class="md-state group relative flex items-center gap-3 rounded-corner-md bg-surface-container-highest p-2.5 text-on-surface select-none [-webkit-touch-callout:none]"
    :class="[isBlocked ? 'opacity-60' : '', disabled ? 'pointer-events-none opacity-38' : '']"
    @click.capture="longPress.onClickCapture"
    @touchstart.passive="longPress.onTouchStart(undefined, $event)"
    @touchmove.passive="longPress.onTouchMove($event)"
    @touchend="longPress.onTouchEnd()"
    @touchcancel="longPress.onTouchCancel()"
    @contextmenu="longPress.onContextMenu(undefined, $event)"
  >
    <div class="relative shrink-0 overflow-hidden rounded-corner-sm" :class="horizontalCoverClass">
      <MediaCoverImage
        :src="item.cover"
        :alt="item.title"
        :aspect-class="aspectClass"
        rounded="rounded-corner-sm"
        bg-class="bg-surface-container-high"
        :fallback-icon="resolvedFallbackIcon"
        fallback-icon-class="h-5 w-5 text-on-surface-variant/60"
        class="h-full w-full"
      />
    </div>

    <div class="min-w-0 flex-1">
      <component
        :is="resolvedTo ? RouterLink : 'button'"
        :to="resolvedTo"
        :type="resolvedTo ? undefined : 'button'"
        :disabled="!resolvedTo && disabled ? true : undefined"
        class="block w-full text-left outline-none after:absolute after:inset-0 after:rounded-corner-md focus-visible:after:outline-3 focus-visible:after:outline-offset-2 focus-visible:after:outline-secondary"
        @click="onPrimaryClick"
      >
        <h3 class="text-title-small truncate text-on-surface">
          {{ item.title }}
        </h3>
        <p v-if="item.subtitle" class="text-body-small mt-0.5 truncate text-on-surface-variant">
          {{ item.subtitle }}
        </p>
      </component>

      <div
        v-if="isBlocked || sourceBadgeText || item.badge?.status"
        class="mt-1 flex flex-wrap items-center gap-1.5"
      >
        <span
          v-if="isBlocked"
          class="text-label-small inline-flex items-center gap-1 rounded-corner-xs bg-error-container px-1.5 py-0.5 text-on-error-container"
        >
          <LuAlertTriangle class="h-3 w-3 shrink-0" aria-hidden="true" />
          <span>{{ blockedLabel }}</span>
        </span>
        <span
          v-else-if="sourceBadgeText"
          class="text-label-small max-w-full truncate rounded-corner-xs bg-surface-container-low px-1.5 py-0.5 text-on-surface-variant"
        >
          {{ sourceBadgeText }}
        </span>
        <span
          v-if="!isBlocked && item.badge?.status"
          class="text-label-small truncate text-on-surface-variant"
        >
          {{ item.badge.status }}
        </span>
      </div>

      <div v-if="progressPercent !== null" class="mt-2">
        <MdLinearProgress
          :value="progressPercent"
          :aria-label="`${item.title} ${progressPercent}%`"
        />
      </div>
    </div>

    <div v-if="$slots.menu || $slots.actions" data-longpress-ignore class="relative z-10 flex shrink-0 items-center gap-0.5">
      <slot name="actions" />
      <MdMenu v-if="$slots.menu" placement="bottom-end" :aria-label="moreAriaLabel">
        <template #trigger="{ toggle, triggerAttrs }">
          <MdIconButton
            v-bind="triggerAttrs"
            size="sm"
            variant="standard"
            :icon="LuMoreVertical"
            :aria-label="moreAriaLabel"
            @click.stop="toggle"
          />
        </template>
        <template #default="{ close }">
          <slot name="menu" :close="close" />
        </template>
      </MdMenu>
    </div>
  </article>

  <!-- Vertical Borderless MD3 Media Poster/Square/Landscape Card -->
  <article
    v-else
    class="group relative flex flex-col text-on-surface select-none [-webkit-touch-callout:none]"
    :class="[isBlocked ? 'opacity-60' : '', disabled ? 'pointer-events-none opacity-38' : '']"
    @click.capture="longPress.onClickCapture"
    @touchstart.passive="longPress.onTouchStart(undefined, $event)"
    @touchmove.passive="longPress.onTouchMove($event)"
    @touchend="longPress.onTouchEnd()"
    @touchcancel="longPress.onTouchCancel()"
    @contextmenu="longPress.onContextMenu(undefined, $event)"
  >
    <div
      class="relative overflow-hidden rounded-corner-md ring-1 ring-inset ring-on-surface/8 transition-shadow duration-200 ease-standard group-hover:shadow-elevation-1"
      :class="coverEffectClass"
    >
      <MediaCoverImage
        :src="item.cover"
        :alt="item.title"
        :aspect-class="aspectClass"
        rounded="rounded-corner-md"
        bg-class="bg-surface-container-high"
        :fallback-icon="resolvedFallbackIcon"
        fallback-icon-class="h-8 w-8 text-on-surface-variant/45 sm:h-10 sm:w-10"
      >
        <!-- Single subtle overlay slot: blocked status OR duration pill -->
        <slot name="cover-badge">
          <span
            v-if="isBlocked"
            class="text-label-small pointer-events-none absolute top-1.5 left-1.5 inline-flex items-center gap-1 rounded-corner-xs bg-error-container/95 px-1.5 py-0.5 text-on-error-container"
          >
            <LuAlertTriangle class="h-3 w-3 shrink-0" aria-hidden="true" />
            <span class="truncate">{{ blockedLabel }}</span>
          </span>
          <span
            v-else-if="durationLabel"
            class="text-label-small pointer-events-none absolute right-1.5 bottom-1.5 rounded-corner-xs bg-scrim/75 px-1.5 py-0.5 tabular-nums text-white"
          >
            {{ durationLabel }}
          </span>
        </slot>

        <!-- Bottom-edge reading/watching progress bar -->
        <div
          v-if="progressPercent !== null"
          class="pointer-events-none absolute right-0 bottom-0 left-0"
        >
          <MdLinearProgress
            :value="progressPercent"
            :aria-label="`${item.title} ${progressPercent}%`"
          />
        </div>
      </MediaCoverImage>

      <!-- Desktop/Tablet Overflow Trigger (visible on touch tablets; hover-reveal on pointer:fine) -->
      <div
        v-if="$slots.menu || $slots.actions"
        data-longpress-ignore
        class="absolute top-1.5 right-1.5 z-20 hidden items-center gap-1 sm:flex"
      >
        <slot name="actions" />
        <MdMenu v-if="$slots.menu" placement="bottom-end" :aria-label="moreAriaLabel">
          <template #trigger="{ open, toggle, triggerAttrs }">
            <button
              type="button"
              v-bind="triggerAttrs"
              :aria-label="moreAriaLabel"
              class="md-state md-touch-target inline-flex h-7 w-7 cursor-pointer items-center justify-center rounded-corner-full bg-scrim/55 text-white backdrop-blur-xs transition-opacity duration-150 ease-standard hover:bg-scrim/75"
              :class="
                open
                  ? 'opacity-100'
                  : 'opacity-85 [@media(hover:hover)]:opacity-0 group-focus-within:opacity-100 group-hover:opacity-100'
              "
              @click.stop="toggle"
            >
              <LuMoreVertical class="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </template>
          <template #default="{ close }">
            <slot name="menu" :close="close" />
          </template>
        </MdMenu>
      </div>
    </div>

    <div class="mt-1.5 min-w-0">
      <component
        :is="resolvedTo ? RouterLink : 'button'"
        :to="resolvedTo"
        :type="resolvedTo ? undefined : 'button'"
        :disabled="!resolvedTo && disabled ? true : undefined"
        class="block w-full text-left outline-none after:absolute after:inset-0 after:rounded-corner-md focus-visible:after:outline-3 focus-visible:after:outline-offset-2 focus-visible:after:outline-secondary"
        @click="onPrimaryClick"
      >
        <h3 class="text-body-medium line-clamp-2 font-medium leading-snug text-on-surface transition-colors duration-150 group-hover:text-primary">
          {{ item.title }}
        </h3>
        <p v-if="item.subtitle" class="text-label-medium mt-0.5 truncate text-on-surface-variant">
          {{ item.subtitle }}
        </p>
      </component>

      <div
        v-if="sourceBadgeText || (!isBlocked && item.badge?.status) || $slots.meta"
        class="mt-1 flex flex-wrap items-center gap-1"
      >
        <span
          v-if="sourceBadgeText"
          class="text-label-small max-w-full truncate rounded-corner-xs bg-surface-container px-1.5 py-0.25 text-on-surface-variant"
        >
          {{ sourceBadgeText }}
        </span>
        <span
          v-if="!isBlocked && item.badge?.status"
          class="text-label-small truncate text-on-surface-variant"
        >
          {{ item.badge.status }}
        </span>
        <slot name="meta" />
      </div>
    </div>
  </article>

  <ActionBottomSheet
    v-if="contextSheetOpen"
    :open="contextSheetOpen"
    :title="item.title"
    :subtitle="item.subtitle || sourceBadgeText"
    :items="contextSheetItems"
    @close="contextSheetOpen = false"
  />
</template>
