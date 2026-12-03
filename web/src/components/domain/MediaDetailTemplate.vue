<script setup lang="ts">
import { computed, ref, useSlots, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import type { RouteLocationRaw } from 'vue-router'
import {
  LuAlertTriangle,
  LuArrowLeft,
  LuBookOpen,
  LuChevronDown,
  LuChevronUp,
  LuMoreVertical,
  LuPlay,
} from 'vue-icons-plus/lu'
import { RouterLink, useRouter } from 'vue-router'
import {
  Alert,
  AlertDescription,
  Badge,
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  MediaCoverImage,
  Progress,
  Skeleton,
  type TabItem,
} from '@/components/ui'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import MediaErrorState from './MediaErrorState.vue'
import {
  aspectClassFor,
  aspectStyleFor,
  resolveCoverAspect,
  type MediaItemCardAspect,
  type MediaItemCoverStyle,
} from './mediaLayout'

export interface MediaDetailTag {
  label: string
  to?: RouteLocationRaw
  value?: string
}

export interface MediaDetailSpec {
  label: string
  value: string
  mono?: boolean
}

const MAX_COLLAPSED_TAGS = 5

const props = withDefaults(
  defineProps<{
    title: string
    subtitle?: string
    cover?: string | null
    coverAlt?: string
    aspect?: MediaItemCardAspect
    coverStyle?: MediaItemCoverStyle
    fallbackIcon?: Component
    showBack?: boolean
    backLabel?: string
    backTo?: RouteLocationRaw
    /** Hidden when 0 or null so unread items keep mobile Hero compact. */
    progressPercent?: number | null
    progressLabel?: string
    /** The single high-emphasis filled primary CTA. */
    primaryActionLabel?: string
    primaryActionIcon?: Component
    primaryActionTo?: RouteLocationRaw
    primaryActionDisabled?: boolean
    primaryActionLoading?: boolean
    /** Optional single tonal secondary action (e.g. Shuffle). */
    secondaryActionLabel?: string
    secondaryActionIcon?: Component
    secondaryActionTo?: RouteLocationRaw
    secondaryActionDisabled?: boolean
    description?: string | null
    tags?: readonly MediaDetailTag[]
    specs?: readonly MediaDetailSpec[]
    specsTitle?: string
    /** Rendered only when > 1 tab exists. */
    tabs?: TabItem<string>[]
    activeTab?: string
    loading?: boolean
    error?: string | null
    availabilityWarning?: string | null
    maxWidthClass?: string
  }>(),
  {
    subtitle: '',
    cover: null,
    coverAlt: '',
    aspect: 'poster',
    coverStyle: 'plain',
    fallbackIcon: undefined,
    showBack: true,
    backLabel: '',
    backTo: undefined,
    progressPercent: null,
    progressLabel: '',
    primaryActionLabel: '',
    primaryActionIcon: undefined,
    primaryActionTo: undefined,
    primaryActionDisabled: false,
    primaryActionLoading: false,
    secondaryActionLabel: '',
    secondaryActionIcon: undefined,
    secondaryActionTo: undefined,
    secondaryActionDisabled: false,
    description: null,
    tags: () => [],
    specs: () => [],
    specsTitle: '',
    tabs: () => [],
    activeTab: '',
    loading: false,
    error: null,
    availabilityWarning: null,
    maxWidthClass: 'max-w-5xl',
  },
)

const emit = defineEmits<{
  back: []
  'primary-action': []
  'secondary-action': []
  'tag-click': [tag: MediaDetailTag]
  'update:activeTab': [tab: string]
  retry: []
}>()

const slots = useSlots()
const router = useRouter()
const overflowOpen = ref(false)
function closeOverflow(): void { overflowOpen.value = false }
const { t } = useI18n()

const descriptionExpanded = ref(false)
const tagsExpanded = ref(false)
const specsExpanded = ref(false)

const resolvedBackLabel = computed(() => props.backLabel || t('common.back'))
const resolvedPrimaryIcon = computed(() => props.primaryActionIcon ?? LuPlay)
const resolvedFallbackIcon = computed(() => props.fallbackIcon ?? LuBookOpen)
const resolvedSpecsTitle = computed(() => props.specsTitle || t('common.details'))

const hasOverflowMenu = computed(
  () => Boolean(slots['overflow-menu']) || Boolean(slots['overflow-danger']),
)

const normalizedProgress = computed<number | null>(() => {
  const raw = props.progressPercent
  if (raw === null || raw === undefined || !Number.isFinite(raw) || raw <= 0) return null
  return Math.min(100, Math.max(1, Math.round(raw)))
})

const parsedAspect = computed(() => resolveCoverAspect(props.aspect))
const isLandscape = computed(() => parsedAspect.value.bucket === 'landscape')
const aspectClass = computed(() => aspectClassFor(props.aspect))
const aspectStyle = computed(() => aspectStyleFor(props.aspect))

const coverSizeClass = computed(() => {
  if (parsedAspect.value.bucket === 'landscape') {
    return 'w-full sm:w-72 md:w-80'
  }
  return 'w-28 sm:w-44 md:w-52'
})

const coverEffectClass = computed(() => {
  if (parsedAspect.value.bucket === 'landscape') return ''
  if (props.coverStyle === 'book') return 'book-shadow'
  if (props.coverStyle === 'album') return 'album-shadow'
  return ''
})

const trimmedDescription = computed(() => props.description?.trim() ?? '')
const canCollapseDescription = computed(() => {
  const text = trimmedDescription.value
  if (!text) return false
  return text.length > 150 || text.split(/\r?\n/).length > 3
})

const visibleTags = computed(() => {
  if (tagsExpanded.value || props.tags.length <= MAX_COLLAPSED_TAGS) {
    return props.tags
  }
  return props.tags.slice(0, MAX_COLLAPSED_TAGS)
})

const hiddenTagsCount = computed(() => Math.max(0, props.tags.length - MAX_COLLAPSED_TAGS))

const moreAriaLabel = computed(() => t('common.moreActions'))
const expandTextLabel = computed(() => t('common.showAll'))
const collapseTextLabel = computed(() => t('nav.showLess'))
const showSkeleton = useDelayedLoading(() => props.loading)
</script>

<template>
  <div class="mx-auto flex w-full flex-col gap-6" :class="maxWidthClass">
    <div v-if="showBack" class="flex items-center">
      <Button
        variant="ghost"
        size="sm"
        class="-ml-2 text-muted-foreground hover:text-foreground"
        @click="backTo ? router.push(backTo) : emit('back')"
      >
        <LuArrowLeft class="size-4" />
        <span>{{ resolvedBackLabel }}</span>
      </Button>
    </div>

    <MediaErrorState
      v-if="error"
      :message="error"
      :retrying="loading"
      @retry="emit('retry')"
    />

    <div v-else-if="loading" class="flex flex-col gap-6" aria-busy="true">
      <div v-if="showSkeleton" class="flex flex-col gap-5 sm:flex-row sm:items-start">
        <Skeleton
          class="shrink-0 self-start rounded-lg"
          :class="[coverSizeClass, aspectClass]"
          :style="aspectStyle"
        />
        <div class="flex flex-1 flex-col gap-3 pt-1">
          <Skeleton class="h-7 w-3/5" />
          <Skeleton class="h-4 w-2/5" />
          <div class="flex gap-2 pt-2">
            <Skeleton class="h-9 w-32 rounded-md" />
            <Skeleton class="size-9 rounded-md" />
          </div>
          <Skeleton class="mt-2 h-16 w-full" />
        </div>
      </div>
    </div>

    <template v-else>
      <Alert
        v-if="availabilityWarning"
        variant="warning"
        class="flex flex-wrap items-center justify-between gap-3"
      >
        <div class="flex min-w-0 flex-1 items-center gap-2.5">
          <LuAlertTriangle class="size-4 shrink-0" aria-hidden="true" />
          <AlertDescription class="text-warning">{{ availabilityWarning }}</AlertDescription>
        </div>
        <div v-if="$slots['warning-actions']" class="flex shrink-0 items-center gap-2">
          <slot name="warning-actions" />
        </div>
      </Alert>

      <section class="flex flex-col gap-4 sm:flex-row sm:items-start sm:gap-6">
        <div
          class="flex gap-4 sm:contents"
          :class="isLandscape ? 'flex-col' : 'flex-row items-start'"
        >
          <div
            class="shrink-0 self-start overflow-hidden rounded-lg border border-border"
            :class="[coverSizeClass, coverEffectClass]"
          >
            <MediaCoverImage
              :src="cover"
              :alt="coverAlt || title"
              :aspect-class="aspectClass"
              :aspect-style="aspectStyle"
              rounded="rounded-lg"
              bg-class="bg-muted"
              :fallback-icon="resolvedFallbackIcon"
              fallback-icon-class="size-10 text-muted-foreground/45"
            />
          </div>

          <div class="min-w-0 flex-1 space-y-1 sm:hidden">
            <h1 class="line-clamp-3 text-lg font-semibold tracking-tight text-foreground">
              {{ title }}
            </h1>
            <p v-if="subtitle" class="line-clamp-2 text-xs text-muted-foreground">
              {{ subtitle }}
            </p>
            <slot name="hero-meta" />
          </div>
        </div>

        <div class="flex min-w-0 flex-1 flex-col justify-between gap-4">
          <div class="flex flex-col gap-3">
            <div class="hidden space-y-1 sm:block">
              <h1 class="text-2xl font-semibold tracking-tight text-foreground">
                {{ title }}
              </h1>
              <p v-if="subtitle" class="text-sm text-muted-foreground">
                {{ subtitle }}
              </p>
              <slot name="hero-meta" />
            </div>

            <div v-if="normalizedProgress !== null" class="max-w-md space-y-1.5">
              <div class="flex items-center justify-between gap-2 text-xs text-muted-foreground">
                <span class="truncate">{{ progressLabel || `${normalizedProgress}%` }}</span>
                <span v-if="progressLabel" class="shrink-0 tabular-nums font-medium text-foreground">{{ normalizedProgress }}%</span>
              </div>
              <Progress :model-value="normalizedProgress" />
            </div>

            <div class="flex flex-wrap items-center gap-2 pt-0.5">
              <Button
                v-if="primaryActionLabel"
                :disabled="primaryActionDisabled"
                :loading="primaryActionLoading"
                @click="primaryActionTo ? router.push(primaryActionTo) : emit('primary-action')"
              >
                <component :is="resolvedPrimaryIcon" v-if="!primaryActionLoading" class="size-4" />
                <span>{{ primaryActionLabel }}</span>
              </Button>

              <Button
                v-if="secondaryActionLabel"
                variant="secondary"
                :disabled="secondaryActionDisabled"
                @click="secondaryActionTo ? router.push(secondaryActionTo) : emit('secondary-action')"
              >
                <component :is="secondaryActionIcon" v-if="secondaryActionIcon" class="size-4" />
                <span>{{ secondaryActionLabel }}</span>
              </Button>

              <slot name="secondary-actions" />

              <DropdownMenu v-if="hasOverflowMenu" v-model:open="overflowOpen">
                <DropdownMenuTrigger as-child>
                  <Button
                    variant="outline"
                    size="icon"
                    :aria-label="moreAriaLabel"
                    :title="moreAriaLabel"
                  >
                    <LuMoreVertical class="size-4" />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" class="min-w-44">
                  <slot name="overflow-menu" :close="closeOverflow" />
                  <template v-if="$slots['overflow-danger']">
                    <DropdownMenuSeparator />
                    <slot name="overflow-danger" :close="closeOverflow" />
                  </template>
                </DropdownMenuContent>
              </DropdownMenu>
            </div>
          </div>

          <div v-if="trimmedDescription" class="space-y-1">
            <p
              class="text-sm leading-relaxed whitespace-pre-line text-muted-foreground"
              :class="descriptionExpanded ? '' : 'line-clamp-3'"
            >
              {{ trimmedDescription }}
            </p>
            <Button
              v-if="canCollapseDescription"
              variant="link"
              size="xs"
              class="h-auto px-0 text-xs"
              @click="descriptionExpanded = !descriptionExpanded"
            >
              {{ descriptionExpanded ? collapseTextLabel : expandTextLabel }}
            </Button>
          </div>

          <div v-if="tags.length > 0" class="flex flex-wrap items-center gap-1.5">
            <template v-for="tag in visibleTags" :key="tag.value ?? tag.label">
              <RouterLink v-if="tag.to" :to="tag.to">
                <Badge variant="secondary" class="hover:bg-secondary/80 transition-colors">
                  {{ tag.label }}
                </Badge>
              </RouterLink>
              <button
                v-else
                type="button"
                class="cursor-pointer"
                @click="emit('tag-click', tag)"
              >
                <Badge variant="secondary" class="hover:bg-secondary/80 transition-colors">
                  {{ tag.label }}
                </Badge>
              </button>
            </template>
            <button
              v-if="hiddenTagsCount > 0"
              type="button"
              class="cursor-pointer"
              @click="tagsExpanded = !tagsExpanded"
            >
              <Badge variant="outline">
                {{ tagsExpanded ? collapseTextLabel : `+${hiddenTagsCount}` }}
              </Badge>
            </button>
          </div>
        </div>
      </section>

      <slot name="after-hero" />

      <div
        v-if="tabs.length > 1"
        role="tablist"
        class="no-scrollbar flex items-stretch overflow-x-auto border-b border-border"
      >
        <button
          v-for="tab in tabs"
          :key="tab.value"
          type="button"
          role="tab"
          :aria-selected="activeTab === tab.value"
          :disabled="tab.disabled"
          class="relative inline-flex h-9 shrink-0 cursor-pointer items-center gap-1.5 px-4 text-sm whitespace-nowrap transition-colors"
          :class="
            activeTab === tab.value
              ? 'font-medium text-foreground'
              : 'text-muted-foreground hover:text-foreground'
          "
          @click="emit('update:activeTab', tab.value)"
        >
          <component :is="tab.icon" v-if="tab.icon" class="size-4" />
          <span>{{ tab.label }}</span>
          <Badge v-if="tab.badge !== undefined" variant="secondary" class="px-1.5 py-0 text-[10px]">
            {{ tab.badge }}
          </Badge>
          <span
            v-if="activeTab === tab.value"
            aria-hidden="true"
            class="pointer-events-none absolute right-0 bottom-0 left-0 h-0.5 bg-primary"
          />
        </button>
      </div>

      <div v-if="$slots.default" class="flex flex-col gap-4">
        <slot />
      </div>

      <section v-if="specs.length > 0" class="pt-2">
        <Button
          variant="ghost"
          size="sm"
          :aria-expanded="specsExpanded"
          class="-ml-2 text-muted-foreground hover:text-foreground"
          @click="specsExpanded = !specsExpanded"
        >
          <span>{{ resolvedSpecsTitle }}</span>
          <LuChevronUp v-if="specsExpanded" class="size-4" aria-hidden="true" />
          <LuChevronDown v-else class="size-4" aria-hidden="true" />
        </Button>

        <dl
          v-if="specsExpanded"
          class="mt-3 grid grid-cols-1 gap-x-6 gap-y-3 rounded-lg border border-border bg-card p-4 sm:grid-cols-2"
        >
          <div v-for="spec in specs" :key="spec.label" class="min-w-0">
            <dt class="text-xs text-muted-foreground">{{ spec.label }}</dt>
            <dd
              class="mt-0.5 text-sm break-words text-foreground"
              :class="spec.mono ? 'font-mono' : ''"
            >
              {{ spec.value }}
            </dd>
          </div>
        </dl>
      </section>
    </template>
  </div>
</template>
