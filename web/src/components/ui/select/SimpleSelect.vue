<script setup lang="ts">
import { computed, nextTick, ref, watch, type HTMLAttributes } from 'vue'
import { LuCheck, LuChevronDown, LuSearch } from 'vue-icons-plus/lu'
import { cn } from '@/lib/utils'
import { Popover, PopoverContent, PopoverTrigger } from '../popover'
import Select from './Select.vue'
import SelectContent from './SelectContent.vue'
import SelectItem from './SelectItem.vue'
import SelectTrigger from './SelectTrigger.vue'
import SelectValue from './SelectValue.vue'
import type { SelectOption } from '.'

const EMPTY_SENTINEL = '__xm_empty_option__'

const props = withDefaults(
  defineProps<{
    modelValue?: string
    options: readonly SelectOption[]
    placeholder?: string
    disabled?: boolean
    size?: 'sm' | 'default'
    ariaLabel?: string
    searchable?: boolean
    searchPlaceholder?: string
    customOptionLabel?: (query: string) => string | null
    normalizeCustomValue?: (query: string) => string
    portalTo?: string | HTMLElement
    class?: HTMLAttributes['class']
  }>(),
  {
    modelValue: '',
    size: 'default',
    disabled: false,
    searchable: false,
    searchPlaceholder: '',
  },
)

const emit = defineEmits<{
  (e: 'update:modelValue', value: string): void
  (e: 'change', value: string): void
  (e: 'open'): void
}>()

const internalValue = computed<string>(() =>
  props.modelValue === '' ? EMPTY_SENTINEL : props.modelValue,
)

function onUpdate(val: string): void {
  const real = val === EMPTY_SENTINEL ? '' : val
  emit('update:modelValue', real)
  emit('change', real)
}

// Searchable combobox state
const popOpen = ref(false)
const query = ref('')
const searchInputRef = ref<HTMLInputElement | null>(null)

watch(popOpen, async (isOpen) => {
  if (isOpen) {
    query.value = ''
    emit('open')
    await nextTick()
    searchInputRef.value?.focus()
  }
})

const selectedLabel = computed(() => {
  const found = props.options.find((o) => o.value === props.modelValue)
  if (found) return found.label
  return props.modelValue || props.placeholder || ''
})

const filteredOptions = computed(() => {
  const q = query.value.trim().toLowerCase()
  if (!q) return props.options
  return props.options.filter(
    (o) => o.label.toLowerCase().includes(q) || o.value.toLowerCase().includes(q),
  )
})

const customCandidate = computed(() => {
  if (!props.customOptionLabel) return null
  const raw = query.value.trim()
  if (!raw) return null
  const normalized = props.normalizeCustomValue ? props.normalizeCustomValue(raw) : raw
  if (!normalized) return null
  if (props.options.some((o) => o.value.toLowerCase() === normalized.toLowerCase())) return null
  const label = props.customOptionLabel(normalized)
  if (!label) return null
  return { value: normalized, label }
})

function pickSearchable(val: string): void {
  popOpen.value = false
  emit('update:modelValue', val)
  emit('change', val)
}
</script>

<template>
  <Popover v-if="searchable" v-model:open="popOpen">
    <PopoverTrigger as-child>
      <button
        type="button"
        role="combobox"
        :aria-expanded="popOpen"
        :aria-label="ariaLabel"
        :disabled="disabled"
        :class="
          cn(
            'border-input dark:bg-input/30 dark:hover:bg-input/50 flex w-full cursor-pointer items-center justify-between gap-2 rounded-md border bg-transparent px-3 text-left text-sm shadow-xs transition-[color,box-shadow] outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50',
            size === 'sm' ? 'h-8 px-2.5 text-xs' : 'h-9',
            props.class,
          )
        "
      >
        <span class="truncate">{{ selectedLabel }}</span>
        <LuChevronDown class="size-4 shrink-0 opacity-50" aria-hidden="true" />
      </button>
    </PopoverTrigger>
    <PopoverContent align="end" role="listbox" class="w-64 p-1.5">
      <div class="relative mb-1.5">
        <LuSearch class="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground" />
        <input
          ref="searchInputRef"
          v-model="query"
          type="text"
          :placeholder="searchPlaceholder"
          class="flex h-8 w-full rounded-md border border-input bg-background pr-2.5 pl-8 text-xs outline-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/50"
          @keydown.enter.prevent="() => {
            if (filteredOptions[0]) pickSearchable(filteredOptions[0].value)
            else if (customCandidate) pickSearchable(customCandidate.value)
          }"
        />
      </div>
      <div class="max-h-60 overflow-y-auto">
        <button
          v-for="opt in filteredOptions"
          :key="opt.value"
          type="button"
          role="option"
          :aria-selected="opt.value === modelValue"
          :disabled="opt.disabled"
          class="flex w-full cursor-pointer items-center justify-between gap-2 rounded-sm px-2 py-1.5 text-left text-xs transition-colors hover:bg-accent hover:text-accent-foreground disabled:pointer-events-none disabled:opacity-50"
          :class="opt.value === modelValue ? 'bg-accent/70 font-medium text-accent-foreground' : ''"
          @click="pickSearchable(opt.value)"
        >
          <span class="min-w-0 flex-1 truncate" :style="opt.previewFont ? { fontFamily: opt.previewFont } : undefined">{{ opt.label }}</span>
          <span v-if="opt.badge" class="shrink-0 rounded bg-muted px-1 py-0.5 text-[10px] text-muted-foreground">{{ opt.badge }}</span>
          <LuCheck v-if="opt.value === modelValue" class="size-3.5 shrink-0" />
        </button>
        <button
          v-if="customCandidate"
          type="button"
          role="option"
          aria-selected="false"
          class="mt-1 flex w-full cursor-pointer items-center gap-2 rounded-sm border-t border-border px-2 py-1.5 text-left text-xs font-medium text-primary hover:bg-accent"
          @click="pickSearchable(customCandidate.value)"
        >
          <span class="truncate">{{ customCandidate.label }}</span>
        </button>
      </div>
    </PopoverContent>
  </Popover>

  <Select
    v-else
    :model-value="internalValue"
    :disabled="disabled"
    @update:model-value="onUpdate"
    @update:open="(o) => { if (o) emit('open') }"
  >
    <SelectTrigger :size="size" :aria-label="ariaLabel" :class="props.class">
      <SelectValue :placeholder="placeholder" />
    </SelectTrigger>
    <SelectContent :to="portalTo">
      <SelectItem
        v-for="opt in options"
        :key="opt.value === '' ? EMPTY_SENTINEL : opt.value"
        :value="opt.value === '' ? EMPTY_SENTINEL : opt.value"
        :disabled="opt.disabled"
      >
        {{ opt.label }}
      </SelectItem>
    </SelectContent>
  </Select>
</template>
