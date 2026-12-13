<script setup lang="ts">
import { computed, ref, useId, type Component, type HTMLAttributes } from 'vue'
import { LuX } from 'vue-icons-plus/lu'
import { cn } from '@/lib/utils'
import { Input } from '../input'
import { Label } from '../label'
import { Textarea } from '../textarea'

defineOptions({ inheritAttrs: false })

const props = withDefaults(
  defineProps<{
    modelValue?: string | number | null
    label?: string
    placeholder?: string
    hint?: string
    error?: string | boolean
    type?: string
    multiline?: boolean
    rows?: number
    size?: 'sm' | 'default'
    leadingIcon?: Component
    clearable?: boolean
    disabled?: boolean
    readonly?: boolean
    required?: boolean
    autocomplete?: string
    name?: string
    min?: number | string
    max?: number | string
    step?: number | string
    maxlength?: number | string
    inputmode?: 'none' | 'text' | 'tel' | 'url' | 'email' | 'numeric' | 'decimal' | 'search'
    monospace?: boolean
    class?: HTMLAttributes['class']
  }>(),
  {
    modelValue: '',
    type: 'text',
    multiline: false,
    rows: 3,
    size: 'default',
    clearable: false,
    disabled: false,
    readonly: false,
    required: false,
    monospace: false,
  },
)

const emit = defineEmits<{
  'update:modelValue': [value: string]
  clear: []
  enter: [value: string]
  focus: [ev: FocusEvent]
  blur: [ev: FocusEvent]
}>()

const fieldId = useId()
const inputRef = ref<InstanceType<typeof Input> | null>(null)
const textareaRef = ref<InstanceType<typeof Textarea> | null>(null)

const errorText = computed(() => (typeof props.error === 'string' ? props.error : ''))
const isInvalid = computed(() => Boolean(props.error))
const strValue = computed(() => String(props.modelValue ?? ''))

function onKeydown(ev: KeyboardEvent): void {
  if (ev.key === 'Enter' && !props.multiline && !ev.isComposing) {
    emit('enter', strValue.value)
  }
}

defineExpose({
  focus: () => (props.multiline ? textareaRef.value?.focus() : inputRef.value?.focus()),
  select: () => inputRef.value?.select(),
  inputRef: computed(() => (props.multiline ? textareaRef.value?.el ?? null : inputRef.value?.el ?? null)),
})
</script>

<template>
  <div :class="cn('flex min-w-0 flex-col gap-1.5', props.class)">
    <Label v-if="label" :for="fieldId" class="text-xs font-medium text-foreground">
      <span>{{ label }}</span>
      <span v-if="required" class="text-destructive">*</span>
    </Label>

    <div class="relative flex items-center">
      <component
        :is="leadingIcon"
        v-if="leadingIcon && !multiline"
        class="pointer-events-none absolute left-2.5 size-4 text-muted-foreground"
        aria-hidden="true"
      />

      <Textarea
        v-if="multiline"
        :id="fieldId"
        ref="textareaRef"
        v-bind="$attrs"
        :model-value="strValue"
        :rows="rows"
        :name="name"
        :placeholder="placeholder"
        :disabled="disabled"
        :readonly="readonly"
        :required="required"
        :maxlength="maxlength"
        :aria-invalid="isInvalid || undefined"
        :class="cn(monospace && 'font-mono text-xs')"
        @update:model-value="emit('update:modelValue', $event)"
        @focus="emit('focus', $event)"
        @blur="emit('blur', $event)"
      />

      <Input
        v-else
        :id="fieldId"
        ref="inputRef"
        v-bind="$attrs"
        :model-value="strValue"
        :type="type"
        :name="name"
        :placeholder="placeholder"
        :disabled="disabled"
        :readonly="readonly"
        :required="required"
        :autocomplete="autocomplete"
        :min="min"
        :max="max"
        :step="step"
        :maxlength="maxlength"
        :inputmode="inputmode"
        :aria-invalid="isInvalid || undefined"
        :class="
          cn(
            size === 'sm' && 'h-8 text-xs',
            leadingIcon && 'pl-8',
            (clearable && strValue.length > 0) || $slots.trailing ? 'pr-8' : '',
            monospace && 'font-mono',
          )
        "
        @update:model-value="emit('update:modelValue', $event)"
        @keydown="onKeydown"
        @focus="emit('focus', $event)"
        @blur="emit('blur', $event)"
      />

      <div
        v-if="!multiline && ((clearable && strValue.length > 0 && !disabled) || $slots.trailing)"
        class="absolute right-1.5 flex items-center gap-0.5"
      >
        <button
          v-if="clearable && strValue.length > 0 && !disabled"
          type="button"
          class="rounded-sm p-1 text-muted-foreground hover:text-foreground cursor-pointer"
          aria-label="Clear"
          @click="emit('update:modelValue', ''); emit('clear')"
        >
          <LuX class="size-3.5" aria-hidden="true" />
        </button>
        <slot name="trailing" />
      </div>
    </div>

    <p v-if="errorText" class="text-xs wrap-anywhere text-destructive">{{ errorText }}</p>
    <p v-else-if="hint" class="text-xs wrap-anywhere text-muted-foreground">{{ hint }}</p>
  </div>
</template>
