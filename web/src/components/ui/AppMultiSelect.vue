<script setup lang="ts">
import { computed, nextTick, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useOverlayBack } from '@/composables/useOverlayBack'
import { LuCheck, LuChevronDown, LuSearch, LuX } from 'vue-icons-plus/lu'
import { PopoverContent, PopoverPortal, PopoverRoot, PopoverTrigger } from 'reka-ui'

export interface MultiSelectOption<T extends string = string> {
  value: T
  label: string
  badge?: string | number
}

const MAX_RENDERED_ITEMS = 120

const props = withDefaults(
  defineProps<{
    modelValue: string[]
    options: MultiSelectOption[]
    label: string
    allPlaceholder: string
    searchPlaceholder?: string
    noMatchText?: string
    clearText?: string
    selectedCountText?: (label: string, count: number) => string
    showingTopText?: (shown: number, total: number) => string
    disabled?: boolean
  }>(),
  {
    searchPlaceholder: '',
    noMatchText: '',
    clearText: '',
    selectedCountText: undefined,
    showingTopText: undefined,
    disabled: false,
  },
)

const emit = defineEmits<{
  'update:modelValue': [value: string[]]
  change: [value: string[]]
}>()

const { t } = useI18n()

const resolvedSearchPlaceholder = computed(
  () => props.searchPlaceholder || t('common.filterPlaceholder'),
)
const resolvedNoMatchText = computed(() => props.noMatchText || t('common.noResults'))
const resolvedClearText = computed(() => props.clearText || t('common.clear'))

function formatSelectedCount(count: number): string {
  if (props.selectedCountText) {
    return props.selectedCountText(props.label, count)
  }
  return t('common.selectedCount', { label: props.label, count })
}

function formatShowingTop(shown: number, total: number): string {
  if (props.showingTopText) {
    return props.showingTopText(shown, total)
  }
  return t('common.showingTop', { shown, total })
}

const listboxId = useId()
const open = ref(false)
useOverlayBack(open, () => setOpen(false))
const query = ref('')
const highlightedIdx = ref(0)
const searchInputRef = ref<HTMLInputElement | null>(null)

function optionDomId(idx: number): string {
  return `${listboxId}-opt-${idx}`
}

const activeDescendantId = computed<string | undefined>(() => {
  if (!open.value || renderedOptions.value.length === 0) return undefined
  const idx = Math.max(0, Math.min(highlightedIdx.value, renderedOptions.value.length - 1))
  return optionDomId(idx)
})

const selectedSet = computed(() => new Set(props.modelValue))

const triggerText = computed(() => {
  if (props.modelValue.length === 0) return props.allPlaceholder
  if (props.modelValue.length === 1) {
    const first = props.modelValue[0]!
    return props.options.find((o) => o.value === first)?.label ?? first
  }
  return formatSelectedCount(props.modelValue.length)
})

const showSearchBox = computed(() => props.options.length > 5)

// Selected items are pinned to the top so users never lose track of checked items in a 500-item list
const matchedOptions = computed(() => {
  const q = query.value.trim().toLowerCase()
  const matched = q
    ? props.options.filter((opt) => opt.label.toLowerCase().includes(q))
    : props.options

  const checked: MultiSelectOption[] = []
  const unchecked: MultiSelectOption[] = []
  for (const opt of matched) {
    if (selectedSet.value.has(opt.value)) {
      checked.push(opt)
    } else {
      unchecked.push(opt)
    }
  }
  return [...checked, ...unchecked]
})

const renderedOptions = computed(() =>
  matchedOptions.value.slice(0, MAX_RENDERED_ITEMS),
)

function setOpen(value: boolean): void {
  open.value = value
  if (value) {
    query.value = ''
    highlightedIdx.value = 0
  }
}

function onOpenFocus(event: Event): void {
  event.preventDefault()
  if (!window.matchMedia('(pointer: coarse)').matches) searchInputRef.value?.focus()
}

function onTriggerKeydown(ev: KeyboardEvent): void {
  if (props.disabled) return
  if (!open.value && (ev.key === 'ArrowDown' || ev.key === 'ArrowUp')) {
    ev.preventDefault()
    setOpen(true)
  } else {
    onMenuKeydown(ev)
  }
}

function onMenuKeydown(ev: KeyboardEvent): void {
  if (!open.value || ev.isComposing) return
  const len = renderedOptions.value.length
  if (ev.key === 'ArrowDown' && len > 0) {
    ev.preventDefault()
    ev.stopPropagation()
    highlightedIdx.value = (highlightedIdx.value + 1) % len
  } else if (ev.key === 'ArrowUp' && len > 0) {
    ev.preventDefault()
    ev.stopPropagation()
    highlightedIdx.value = (highlightedIdx.value - 1 + len) % len
  } else if (ev.key === 'Home' && len > 0) {
    ev.preventDefault()
    ev.stopPropagation()
    highlightedIdx.value = 0
  } else if (ev.key === 'End' && len > 0) {
    ev.preventDefault()
    ev.stopPropagation()
    highlightedIdx.value = len - 1
  } else if (
    (ev.key === 'Enter' || (ev.key === ' ' && document.activeElement !== searchInputRef.value)) &&
    len > 0
  ) {
    ev.preventDefault()
    ev.stopPropagation()
    const picked = renderedOptions.value[highlightedIdx.value]
    if (picked) toggleValue(picked.value)
  }
}

function toggleValue(val: string): void {
  const next = selectedSet.value.has(val)
    ? props.modelValue.filter((v) => v !== val)
    : [...props.modelValue, val]
  emit('update:modelValue', next)
  emit('change', next)
}

function clearAll(): void {
  if (props.modelValue.length === 0) return
  emit('update:modelValue', [])
  emit('change', [])
}

watch(renderedOptions, () => {
  if (highlightedIdx.value >= renderedOptions.value.length) highlightedIdx.value = 0
})

watch(highlightedIdx, async idx => {
  await nextTick()
  document.getElementById(optionDomId(idx))?.scrollIntoView({ block: 'nearest' })
})
</script>

<template>
  <PopoverRoot :open="open" @update:open="setOpen">
    <PopoverTrigger as-child>
      <button
        type="button"
        role="combobox"
        aria-haspopup="listbox"
        :aria-expanded="open"
        :aria-controls="open ? listboxId : undefined"
        :aria-activedescendant="activeDescendantId"
        :aria-label="label"
        :disabled="disabled"
        class="inline-flex h-10 w-full min-w-0 sm:h-9 cursor-pointer items-center justify-between gap-2 rounded-md border px-3 text-left text-sm shadow-xs transition outline-none select-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50"
        :class="[
          open
            ? 'border-ring bg-background text-foreground ring-[3px] ring-ring/50'
            : modelValue.length > 0
              ? 'border-input bg-secondary/60 text-foreground'
              : 'border-input bg-background text-foreground hover:bg-accent/50',
        ]"
        @keydown="onTriggerKeydown"
      >
        <span class="truncate">{{ triggerText }}</span>
        <span class="flex shrink-0 items-center gap-1">
          <span
            v-if="modelValue.length > 1"
            class="rounded-full bg-primary px-1.5 py-0.5 text-[11px] font-medium tabular-nums text-primary-foreground"
          >
            {{ modelValue.length }}
          </span>
          <LuChevronDown
            class="size-4 text-muted-foreground transition-transform duration-150"
            :class="open ? 'rotate-180 text-foreground' : ''"
          />
        </span>
      </button>
    </PopoverTrigger>
    <PopoverPortal>
      <PopoverContent
        align="start"
        :side-offset="6"
        :collision-padding="8"
        :aria-label="label"
        class="z-[var(--z-popover)] flex max-h-[var(--reka-popover-content-available-height)] w-[max(14.5rem,var(--reka-popover-trigger-width))] max-w-[var(--reka-popover-content-available-width)] flex-col overflow-y-auto rounded-md border bg-popover p-1 text-popover-foreground shadow-md"
        @open-auto-focus="onOpenFocus"
        @keydown="onMenuKeydown"
      >
        <div
          v-if="$slots.header"
          class="mb-1 border-b border-border px-2 py-1.5"
        >
          <slot name="header" />
        </div>

        <div v-if="showSearchBox" class="relative px-1 pb-1.5">
          <LuSearch
            class="pointer-events-none absolute top-1/2 left-3.5 -mt-0.5 size-3.5 -translate-y-1/2 text-muted-foreground"
          />
          <input
            ref="searchInputRef"
            v-model="query"
            type="text"
            :placeholder="resolvedSearchPlaceholder"
            class="flex h-8 w-full rounded-md border border-input bg-background pr-7 pl-8 text-xs outline-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/50"
          />
          <button
            v-if="query"
            type="button"
            class="absolute top-1/2 right-2.5 -mt-0.5 -translate-y-1/2 rounded-sm p-0.5 text-muted-foreground hover:text-foreground"
            :aria-label="resolvedClearText"
            @click="query = ''"
          >
            <LuX class="size-3.5" />
          </button>
        </div>

        <div
          :id="listboxId"
          role="listbox"
          aria-multiselectable="true"
          :aria-label="label"
          class="min-h-10 max-h-60 overflow-y-auto overscroll-contain"
        >
          <div
            v-if="renderedOptions.length === 0"
            class="py-6 text-center text-xs text-muted-foreground"
          >
            {{ resolvedNoMatchText }}
          </div>

          <button
            v-for="(opt, idx) in renderedOptions"
            :id="optionDomId(idx)"
            :key="opt.value"
            type="button"
            role="option"
            :aria-selected="selectedSet.has(opt.value)"
            class="flex min-h-10 w-full cursor-pointer items-center justify-between gap-2 rounded-sm px-2 text-left text-sm transition-colors"
            :class="
              selectedSet.has(opt.value)
                ? 'bg-accent text-accent-foreground'
                : idx === highlightedIdx
                  ? 'bg-accent/60 text-accent-foreground'
                  : 'text-popover-foreground hover:bg-accent/50'
            "
            @mouseenter="highlightedIdx = idx"
            @click="toggleValue(opt.value)"
          >
            <span class="flex min-w-0 items-center gap-2.5">
              <span
                class="flex size-4 shrink-0 items-center justify-center rounded-[4px] border transition-colors"
                :class="
                  selectedSet.has(opt.value)
                    ? 'border-primary bg-primary text-primary-foreground'
                    : 'border-input bg-transparent'
                "
              >
                <LuCheck v-if="selectedSet.has(opt.value)" class="size-3" />
              </span>
              <span class="truncate">{{ opt.label }}</span>
            </span>

            <span
              v-if="opt.badge !== undefined"
              class="shrink-0 rounded bg-muted px-1.5 py-0.5 text-[11px] tabular-nums text-muted-foreground"
            >
              {{ opt.badge }}
            </span>
          </button>

          <p
            v-if="matchedOptions.length > MAX_RENDERED_ITEMS"
            class="px-2 py-1.5 text-center text-[11px] text-muted-foreground"
          >
            {{ formatShowingTop(MAX_RENDERED_ITEMS, matchedOptions.length) }}
          </p>
        </div>

        <div
          v-if="modelValue.length > 0"
          class="mt-1 flex shrink-0 flex-wrap items-center justify-between border-t border-border px-2 pt-1.5 pb-0.5"
        >
          <span class="text-xs text-muted-foreground">
            {{ formatSelectedCount(modelValue.length) }}
          </span>
          <button
            type="button"
            class="cursor-pointer rounded-sm px-2 py-0.5 text-xs font-medium text-primary hover:bg-accent"
            @click="clearAll"
          >
            {{ resolvedClearText }}
          </button>
        </div>
      </PopoverContent>
    </PopoverPortal>
  </PopoverRoot>
</template>
