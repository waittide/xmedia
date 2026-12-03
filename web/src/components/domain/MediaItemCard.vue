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
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  MediaCoverImage,
  Progress,
  type ActionSheetItem,
} from '@/components/ui'
import { useLongPress } from '@/composables/useLongPress'
import { useSnackbarStore } from '@/stores/snackbar'
import { isAvailabilityBlocked, type MediaItemVM } from '@/sources'
import {
  aspectClassFor,
  aspectStyleFor,
  fixedHeightThumbStyleFor,
  resolveCoverAspect,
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
const menuOpen = ref(false)
function closeMenu(): void { menuOpen.value = false }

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

const parsedAspect = computed(() => resolveCoverAspect(props.aspect))
const isVideoCard = computed(
  () => props.layout === 'vertical' && parsedAspect.value.bucket === 'landscape',
)
const resolvedDurationLabel = computed(() => props.durationLabel || props.item.durationLabel || '')
const aspectClass = computed(() => aspectClassFor(props.aspect))
const aspectStyle = computed(() => aspectStyleFor(props.aspect))

const horizontalCoverStyle = computed(() => {
  const heightPx = parsedAspect.value.bucket === 'portrait' ? 80 : 64
  return fixedHeightThumbStyleFor(props.aspect, heightPx)
})

const coverEffectClass = computed(() => {
  if (props.layout === 'horizontal') return ''
  if (parsedAspect.value.bucket === 'landscape') return ''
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
    class="group relative flex items-center gap-3 rounded-md bg-muted p-2.5 text-foreground select-none [-webkit-touch-callout:none]"
    :class="[isBlocked ? 'opacity-60' : '', disabled ? 'pointer-events-none opacity-38' : '']"
    @click.capture="longPress.onClickCapture"
    @touchstart.passive="longPress.onTouchStart(undefined, $event)"
    @touchmove.passive="longPress.onTouchMove($event)"
    @touchend="longPress.onTouchEnd()"
    @touchcancel="longPress.onTouchCancel()"
    @contextmenu="longPress.onContextMenu(undefined, $event)"
  >
    <div class="relative shrink-0 overflow-hidden rounded-md" :style="horizontalCoverStyle">
      <MediaCoverImage
        :src="item.cover"
        :alt="item.title"
        :aspect-class="aspectClass"
        :aspect-style="aspectStyle"
        rounded="rounded-md"
        bg-class="bg-muted"
        :fallback-icon="resolvedFallbackIcon"
        fallback-icon-class="h-5 w-5 text-muted-foreground/60"
        class="h-full w-full"
      />
    </div>

    <div class="min-w-0 flex-1">
      <component
        :is="resolvedTo ? RouterLink : 'button'"
        :to="resolvedTo"
        :type="resolvedTo ? undefined : 'button'"
        :disabled="!resolvedTo && disabled ? true : undefined"
        class="block w-full text-left outline-none after:absolute after:inset-0 after:rounded-md focus-visible:after:outline-3 focus-visible:after:outline-offset-2 focus-visible:after:outline-secondary"
        @click="onPrimaryClick"
      >
        <h3 class="text-sm font-medium truncate text-foreground">
          {{ item.title }}
        </h3>
        <p v-if="item.subtitle" class="text-xs mt-0.5 truncate text-muted-foreground">
          {{ item.subtitle }}
        </p>
      </component>

      <div
        v-if="isBlocked || sourceBadgeText || item.badge?.status"
        class="mt-1 flex flex-wrap items-center gap-1.5"
      >
        <span
          v-if="isBlocked"
          class="text-[11px] font-medium inline-flex items-center gap-1 rounded-sm bg-destructive/15 px-1.5 py-0.5 text-destructive"
        >
          <LuAlertTriangle class="h-3 w-3 shrink-0" aria-hidden="true" />
          <span>{{ blockedLabel }}</span>
        </span>
        <span
          v-else-if="sourceBadgeText"
          class="text-[11px] font-medium max-w-full truncate rounded-sm bg-card px-1.5 py-0.5 text-muted-foreground"
        >
          {{ sourceBadgeText }}
        </span>
        <span
          v-if="!isBlocked && item.badge?.status"
          class="text-[11px] font-medium truncate text-muted-foreground"
        >
          {{ item.badge.status }}
        </span>
      </div>

      <div v-if="progressPercent !== null" class="mt-2">
        <Progress :model-value="progressPercent" :aria-label="`${item.title} ${progressPercent}%`" />
      </div>
    </div>

    <div v-if="$slots.menu || $slots.actions" data-longpress-ignore class="relative z-10 flex shrink-0 items-center gap-0.5">
      <slot name="actions" />
      <DropdownMenu v-if="$slots.menu" v-model:open="menuOpen">
        <DropdownMenuTrigger as-child>
          <Button
            size="icon-xs"
            variant="ghost"
            :aria-label="moreAriaLabel"
            @click.stop
          >
            <LuMoreVertical class="size-3.5" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <slot name="menu" :close="closeMenu" />
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  </article>

  <!-- Vertical Media Poster/Square/Landscape Card (shadcn-vue card container for landscape video feeds) -->
  <article
    v-else
    class="group relative flex flex-col text-foreground select-none [-webkit-touch-callout:none]"
    :class="[
      isVideoCard
        ? 'overflow-hidden rounded-lg border border-border/80 bg-card transition-colors duration-150 hover:border-border hover:shadow-xs'
        : '',
      isBlocked ? 'opacity-60' : '',
      disabled ? 'pointer-events-none opacity-38' : '',
    ]"
    @click.capture="longPress.onClickCapture"
    @touchstart.passive="longPress.onTouchStart(undefined, $event)"
    @touchmove.passive="longPress.onTouchMove($event)"
    @touchend="longPress.onTouchEnd()"
    @touchcancel="longPress.onTouchCancel()"
    @contextmenu="longPress.onContextMenu(undefined, $event)"
  >
    <div
      class="relative overflow-hidden"
      :class="[
        isVideoCard
          ? 'bg-muted'
          : 'rounded-md ring-1 ring-inset ring-border/70 transition-shadow duration-200 group-hover:shadow-xs',
        coverEffectClass,
      ]"
    >
      <MediaCoverImage
        :src="item.cover"
        :alt="item.title"
        :aspect-class="aspectClass"
        :aspect-style="aspectStyle"
        :rounded="isVideoCard ? 'rounded-none' : 'rounded-md'"
        bg-class="bg-muted"
        :fallback-icon="resolvedFallbackIcon"
        fallback-icon-class="h-8 w-8 text-muted-foreground/45 sm:h-10 sm:w-10"
      >
        <!-- Single subtle overlay slot: blocked status OR duration pill -->
        <slot name="cover-badge">
          <span
            v-if="isBlocked"
            class="text-[11px] font-medium pointer-events-none absolute top-1.5 left-1.5 inline-flex items-center gap-1 rounded-sm bg-destructive/15/95 px-1.5 py-0.5 text-destructive"
          >
            <LuAlertTriangle class="h-3 w-3 shrink-0" aria-hidden="true" />
            <span class="truncate">{{ blockedLabel }}</span>
          </span>
          <span
            v-else-if="resolvedDurationLabel"
            class="text-[11px] font-medium pointer-events-none absolute right-1.5 bottom-1.5 rounded-sm bg-black/75 px-1.5 py-0.5 tabular-nums text-white"
          >
            {{ resolvedDurationLabel }}
          </span>
        </slot>

        <!-- Bottom-edge reading/watching progress bar -->
        <div
          v-if="progressPercent !== null"
          class="pointer-events-none absolute right-0 bottom-0 left-0"
        >
          <Progress
            :model-value="progressPercent"
            :aria-label="`${item.title} ${progressPercent}%`"
            class="h-1 rounded-none bg-black/35"
          />
        </div>
      </MediaCoverImage>

      <!-- Desktop/Tablet Overflow Trigger (non-video cards; video cards place menu neatly in footer) -->
      <div
        v-if="($slots.menu && !isVideoCard) || $slots.actions"
        data-longpress-ignore
        class="absolute top-1.5 right-1.5 z-20 hidden items-center gap-1 sm:flex"
      >
        <slot name="actions" />
        <DropdownMenu v-if="$slots.menu && !isVideoCard">
          <DropdownMenuTrigger as-child>
            <button
              type="button"
              :aria-label="moreAriaLabel"
              class="inline-flex h-7 w-7 cursor-pointer items-center justify-center rounded-full bg-black/55 text-white backdrop-blur-xs transition-opacity duration-150 hover:bg-black/75 opacity-85 data-[state=open]:opacity-100 [@media(hover:hover)]:opacity-0 group-focus-within:opacity-100 group-hover:opacity-100"
              @click.stop
            >
              <LuMoreVertical class="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" side="bottom">
            <slot name="menu" :close="() => {}" />
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
    </div>

    <div
      :class="
        isVideoCard
          ? 'flex min-w-0 flex-1 flex-col justify-between gap-1.5 p-2 sm:p-2.5'
          : 'mt-1.5 min-w-0'
      "
    >
      <component
        :is="resolvedTo ? RouterLink : 'button'"
        :to="resolvedTo"
        :type="resolvedTo ? undefined : 'button'"
        :disabled="!resolvedTo && disabled ? true : undefined"
        class="block w-full text-left outline-none after:absolute after:inset-0 focus-visible:after:outline-3 focus-visible:after:outline-offset-2 focus-visible:after:outline-secondary"
        :class="isVideoCard ? 'after:rounded-lg' : 'after:rounded-md'"
        @click="onPrimaryClick"
      >
        <h3
          class="line-clamp-2 font-medium leading-snug text-foreground transition-colors duration-150 group-hover:text-primary"
          :class="isVideoCard ? 'text-[13px] sm:text-sm' : 'text-sm'"
        >
          {{ item.title }}
        </h3>
        <p
          v-if="!isVideoCard && item.subtitle"
          class="text-xs font-medium mt-0.5 truncate text-muted-foreground"
        >
          {{ item.subtitle }}
        </p>
      </component>

      <!-- Video Card Footer Meta + Always-Accessible Menu Trigger -->
      <div
        v-if="isVideoCard"
        class="flex items-end justify-between gap-1"
      >
        <div class="min-w-0 flex-1 space-y-0.5">
          <p
            v-if="item.subtitle"
            class="text-[11px] sm:text-xs truncate text-muted-foreground"
          >
            {{ item.subtitle }}
          </p>
          <div
            v-if="sourceBadgeText || (!isBlocked && item.badge?.status) || $slots.meta"
            class="flex flex-wrap items-center gap-1"
          >
            <span
              v-if="sourceBadgeText"
              class="text-[10px] font-medium max-w-full truncate rounded-sm bg-muted px-1.5 py-0.25 text-muted-foreground"
            >
              {{ sourceBadgeText }}
            </span>
            <span
              v-if="!isBlocked && item.badge?.status"
              class="text-[10px] font-medium truncate text-muted-foreground"
            >
              {{ item.badge.status }}
            </span>
            <slot name="meta" />
          </div>
        </div>

        <div v-if="$slots.menu" data-longpress-ignore class="relative z-20 -mr-1 shrink-0">
          <DropdownMenu v-model:open="menuOpen">
            <DropdownMenuTrigger as-child>
              <button
                type="button"
                :aria-label="moreAriaLabel"
                class="inline-flex size-6 cursor-pointer items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                @click.stop
              >
                <LuMoreVertical class="size-3.5" aria-hidden="true" />
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" side="bottom">
              <slot name="menu" :close="closeMenu" />
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </div>

      <!-- Non-Video Card Footer Badges -->
      <div
        v-else-if="sourceBadgeText || (!isBlocked && item.badge?.status) || $slots.meta"
        class="mt-1 flex flex-wrap items-center gap-1"
      >
        <span
          v-if="sourceBadgeText"
          class="text-[11px] font-medium max-w-full truncate rounded-sm bg-muted px-1.5 py-0.25 text-muted-foreground"
        >
          {{ sourceBadgeText }}
        </span>
        <span
          v-if="!isBlocked && item.badge?.status"
          class="text-[11px] font-medium truncate text-muted-foreground"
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
