<script setup lang="ts">
import { computed } from 'vue'
import { LuChevronRight, LuMoreVertical } from 'vue-icons-plus/lu'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  Progress,
} from '@/components/ui'
const props = withDefaults(
  defineProps<{
    badge: string
    title: string
    metaText?: string
    progressText?: string
    progressPercent?: number | null
    completed?: boolean
    completedLabel?: string
    missing?: boolean
    missingLabel?: string
    active?: boolean
    disabled?: boolean
    menuAriaLabel?: string
  }>(),
  {
    metaText: '',
    progressText: '',
    progressPercent: null,
    completed: false,
    completedLabel: '',
    missing: false,
    missingLabel: '',
    active: false,
    disabled: false,
    menuAriaLabel: '',
  },
)

const emit = defineEmits<{
  open: []
}>()

const normalizedProgress = computed<number | null>(() => {
  if (props.progressPercent === null || props.progressPercent === undefined) return null
  if (!Number.isFinite(props.progressPercent) || props.progressPercent <= 0) return null
  return Math.min(100, Math.max(0, Math.round(props.progressPercent)))
})
</script>

<template><div
    class="group flex items-center gap-2 px-4 py-3 transition-colors duration-150 hover:bg-muted/70 sm:px-5"
    :class="[ missing || disabled ? 'opacity-55' : '', active ? 'bg-secondary/35' : '', ]"
  >
    <button
      type="button"
      :disabled="disabled || missing"
      class="flex min-w-0 flex-1 cursor-pointer items-center justify-between gap-3 text-left outline-none focus-visible:rounded-md focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-secondary disabled:cursor-default"
      @click="emit('open')"
    >
      <div class="min-w-0 flex-1 space-y-1">
        <div class="flex flex-wrap items-center gap-2">
          <span
            class="text-xs font-medium shrink-0 rounded-sm bg-muted px-2 py-0.5 text-foreground"
          >
            {{ badge }}
          </span><span
            class="text-sm font-medium min-w-0 truncate"
            :class="completed ? 'text-muted-foreground' : 'text-foreground group-hover:text-primary'"
          >
            {{ title }}
          </span><span
            v-if="completed && completedLabel"
            class="text-[11px] font-medium shrink-0 rounded-full bg-success/15 px-2 py-0.5 text-success"
          >
            {{ completedLabel }}
          </span><span
            v-if="missing && missingLabel"
            class="text-[11px] font-medium shrink-0 rounded-full bg-destructive/15 px-2 py-0.5 text-destructive"
          >
            {{ missingLabel }}
          </span>
        </div><div
          v-if="metaText || progressText || normalizedProgress !== null"
          class="flex flex-wrap items-center gap-3 text-xs text-muted-foreground"
        >
          <span v-if="metaText">{{ metaText }}</span><span v-if="progressText" class="text-xs font-medium text-primary">
            {{ progressText }}
          </span><div v-if="normalizedProgress !== null" class="w-24 shrink-0">
            <Progress :model-value="normalizedProgress" :aria-label="`${title} ${normalizedProgress}%`" />
          </div>
        </div>
      </div><slot name="trailing">
        <LuChevronRight
          v-if="!disabled && !missing && !$slots.menu"
          class="h-4 w-4 shrink-0 text-muted-foreground/70 transition-transform duration-150 group-hover:translate-x-0.5 group-hover:text-primary"
          aria-hidden="true"
        />
      </slot>
    </button><div v-if="$slots.menu" class="shrink-0" @click.stop>
      <DropdownMenu><DropdownMenuTrigger as-child><Button variant="ghost" size="icon-sm" :aria-label="menuAriaLabel"><component :is="LuMoreVertical" class="size-4" aria-hidden="true" /></Button></DropdownMenuTrigger><DropdownMenuContent align="end" side="bottom"><slot name="menu" :close="() => {}" /></DropdownMenuContent></DropdownMenu>
    </div>
  </div></template>
