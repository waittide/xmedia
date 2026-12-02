<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { ref } from 'vue'
import { cn } from '@/lib/utils'

const props = defineProps<{
  class?: HTMLAttributes['class']
  defaultValue?: string | number
  modelValue?: string | number
}>()

const emits = defineEmits<{
  (e: 'update:modelValue', payload: string): void
}>()

const textareaEl = ref<HTMLTextAreaElement | null>(null)

function onInput(event: Event): void {
  emits('update:modelValue', (event.target as HTMLTextAreaElement).value)
}

defineExpose({
  el: textareaEl,
  focus: () => textareaEl.value?.focus(),
})
</script>

<template>
  <textarea
    ref="textareaEl"
    data-slot="textarea"
    :value="modelValue ?? defaultValue ?? ''"
    :class="
      cn(
        'border-input placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-ring/50 aria-invalid:ring-destructive/20 dark:aria-invalid:ring-destructive/40 aria-invalid:border-destructive dark:bg-input/30 flex min-h-16 w-full rounded-md border bg-transparent px-3 py-2 text-sm shadow-xs transition-[color,box-shadow] outline-none focus-visible:ring-[3px] disabled:cursor-not-allowed disabled:opacity-50',
        props.class,
      )
    "
    @input="onInput"
  />
</template>
