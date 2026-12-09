<script setup lang="ts">
import { computed, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuCheck, LuChevronDown, LuCloud, LuDatabase, LuGlobe, LuHardDrive } from 'vue-icons-plus/lu'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
  SegmentedControl,
  type SegmentedOption,
} from '@/components/ui'
import { useSourceFilter, type SourceScope } from '@/sources'
import type { MediaKind } from '@/types/api'

const props = withDefaults(
  defineProps<{
    modelValue?: SourceScope
    domain?: MediaKind
    syncUrl?: boolean
    showPool?: boolean
    showRemote?: boolean
    mode?: 'tabs' | 'segmented' | 'chip-menu'
    size?: 'sm' | 'md'
    fullWidth?: boolean
    disabled?: boolean
    localLabel?: string
    poolLabel?: string
    onlineLabel?: string
    remoteLabel?: string
    ariaLabel?: string
  }>(),
  {
    modelValue: undefined,
    domain: undefined,
    syncUrl: undefined,
    showPool: true,
    showRemote: undefined,
    mode: 'tabs',
    size: 'sm',
    fullWidth: false,
    disabled: false,
    localLabel: '',
    poolLabel: '',
    onlineLabel: '',
    remoteLabel: '',
    ariaLabel: '',
  },
)

const emit = defineEmits<{
  'update:modelValue': [scope: SourceScope]
  change: [scope: SourceScope]
}>()

const { t } = useI18n()

const shouldSyncUrl = computed(() => {
  if (props.syncUrl !== undefined) return props.syncUrl
  return props.domain !== undefined && props.modelValue === undefined
})

const sourceFilter = props.domain
  ? useSourceFilter(() => props.domain!, {
      autoLoad: props.showRemote === undefined,
    })
  : null

const activeScope = computed<SourceScope>(() => {
  if (props.modelValue !== undefined) return props.modelValue
  if (sourceFilter) return sourceFilter.filter.value.scope
  return 'local'
})

const includeRemote = computed(() => {
  if (props.showRemote !== undefined) return props.showRemote
  if (activeScope.value === 'remote') return true
  return Boolean(sourceFilter?.hasRemoteRepositories.value)
})

const options = computed<readonly SegmentedOption<SourceScope>[]>(() => {
  const list: SegmentedOption<SourceScope>[] = [
    {
      value: 'local',
      label: props.localLabel || t('domainUi.scopeLocal'),
      icon: LuHardDrive,
    },
  ]
  if (props.showPool) {
    list.push({
      value: 'pool',
      label: props.poolLabel || t('domainUi.scopePool'),
      icon: LuDatabase,
    })
  }
  list.push({
    value: 'online',
    label: props.onlineLabel || t('domainUi.scopeOnline'),
    icon: LuGlobe,
  })
  if (includeRemote.value) {
    list.push({
      value: 'remote',
      label: props.remoteLabel || t('domainUi.scopeRemote'),
      icon: LuCloud,
    })
  }
  return list
})

const activeOption = computed(
  () => options.value.find((opt) => opt.value === activeScope.value) ?? options.value[0]!,
)

const activeIcon = computed<Component | undefined>(() => activeOption.value.icon)

const longestOptionLabel = computed(() =>
  options.value.reduce((best, opt) => (opt.label.length > best.length ? opt.label : best), ''),
)

const resolvedAriaLabel = computed(
  () => props.ariaLabel || t('domainUi.scopeAriaLabel'),
)

async function handleSelect(nextScope: SourceScope): Promise<void> {
  if (nextScope === activeScope.value && props.modelValue !== undefined) return
  emit('update:modelValue', nextScope)
  emit('change', nextScope)
  if (shouldSyncUrl.value && sourceFilter) {
    await sourceFilter.setScope(nextScope)
  }
}
</script>

<template>
  <!-- Clean shadcn underline/primary tabs -->
  <div
    v-if="mode === 'tabs'"
    role="tablist"
    :aria-label="resolvedAriaLabel"
    data-scope-switch
    data-scope-mode="tabs"
    :data-scope="activeScope"
    class="no-scrollbar flex w-full items-stretch overflow-x-auto overflow-y-hidden border-b border-border"
  >
    <button
      v-for="opt in options"
      :key="opt.value"
      type="button"
      role="tab"
      :aria-selected="activeScope === opt.value"
      :disabled="disabled"
      class="relative inline-flex h-9 flex-1 shrink-0 cursor-pointer items-center justify-center px-3 text-sm whitespace-nowrap transition-colors outline-none select-none sm:flex-none sm:px-4 disabled:pointer-events-none disabled:opacity-50"
      :class="
        activeScope === opt.value
          ? 'font-medium text-foreground'
          : 'text-muted-foreground hover:text-foreground'
      "
      @click="handleSelect(opt.value)"
    >
      <span>{{ opt.label }}</span>
      <span
        v-if="activeScope === opt.value"
        aria-hidden="true"
        class="pointer-events-none absolute right-0 bottom-0 left-0 h-0.5 bg-primary"
      />
    </button>
  </div>

  <!-- Compact <600px Toolbar Scope Chip Menu -->
  <div
    v-else-if="mode === 'chip-menu'"
    data-scope-switch
    data-scope-mode="chip-menu"
    :data-scope="activeScope"
    class="inline-flex shrink-0"
  >
    <DropdownMenu>
      <DropdownMenuTrigger as-child>
        <Button
          variant="outline"
          size="sm"
          :disabled="disabled"
          :aria-label="resolvedAriaLabel"
          class="gap-1.5"
        >
          <component :is="activeIcon" v-if="activeIcon" class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
          <span
            :data-sizer="longestOptionLabel"
            class="inline-grid items-center justify-items-start after:pointer-events-none after:invisible after:col-start-1 after:row-start-1 after:h-0 after:overflow-hidden after:select-none after:content-[attr(data-sizer)]"
          >
            <span class="col-start-1 row-start-1">{{ activeOption.label }}</span>
          </span>
          <LuChevronDown class="size-3.5 shrink-0 opacity-60" aria-hidden="true" />
        </Button>
      </DropdownMenuTrigger>

      <DropdownMenuContent align="start" class="min-w-40">
        <DropdownMenuItem
          v-for="opt in options"
          :key="opt.value"
          @select="handleSelect(opt.value)"
        >
          <component :is="opt.icon" v-if="opt.icon" class="size-4 text-muted-foreground" aria-hidden="true" />
          <span class="flex-1">{{ opt.label }}</span>
          <LuCheck v-if="opt.value === activeScope" class="size-4 text-primary" aria-hidden="true" />
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  </div>

  <!-- Standard shadcn Segmented Control -->
  <div
    v-else
    data-scope-switch
    data-scope-mode="segmented"
    :data-scope="activeScope"
    class="max-w-full"
    :class="fullWidth ? 'flex w-full sm:inline-flex sm:w-auto' : 'inline-flex'"
  >
    <SegmentedControl
      :model-value="activeScope"
      :options="options"
      :size="size === 'sm' ? 'sm' : 'default'"
      :full-width="fullWidth"
      :aria-label="resolvedAriaLabel"
      @update:model-value="handleSelect($event as SourceScope)"
    />
  </div>
</template>
