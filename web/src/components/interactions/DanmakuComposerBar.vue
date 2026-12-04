<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuPalette, LuSend } from 'vue-icons-plus/lu'
import type { DanmakuMode } from '@/api/interactions'
import { Button, Input, Popover, PopoverContent, PopoverTrigger } from '@/components/ui'

const props = withDefaults(
  defineProps<{
    sending?: boolean
    portalTo?: string | HTMLElement
    compact?: boolean
    placeholder?: string
  }>(),
  {
    sending: false,
    portalTo: undefined,
    compact: false,
    placeholder: '',
  },
)

const emit = defineEmits<{
  send: [payload: { text: string; mode: DanmakuMode; color: string }]
  'focus-change': [focused: boolean]
}>()

const { t } = useI18n()

const COLOR_SWATCHES = [
  '#FFFFFF',
  '#FDE047',
  '#60A5FA',
  '#4ADE80',
  '#F87171',
  '#F472B6',
  '#C084FC',
  '#FB923C',
]

const text = ref('')
const mode = ref<DanmakuMode>('scroll')
const color = ref('#FFFFFF')
const styleMenuOpen = ref(false)

function handleSubmit(): void {
  const clean = text.value.trim()
  if (!clean) return
  emit('send', { text: clean, mode: mode.value, color: color.value })
  text.value = ''
}
</script>

<template>
  <form
    data-immersive-ignore
    class="flex items-center gap-1.5 rounded-md border border-border/70 bg-background/75 px-1.5 py-1 backdrop-blur-md"
    :class="compact ? 'w-full max-w-xs' : 'w-full max-w-md'"
    @submit.prevent="handleSubmit"
    @click.stop
    @keydown.stop
  >
    <Popover v-model:open="styleMenuOpen">
      <PopoverTrigger as-child>
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          class="size-7 shrink-0"
          :title="t('interactions.danmakuSettings')"
          :aria-label="t('interactions.danmakuSettings')"
          @click.stop
        >
          <span
            class="flex size-4 items-center justify-center rounded-sm border border-border/80"
            :style="{ backgroundColor: color }"
          >
            <LuPalette
              class="size-2.5"
              :class="color === '#FFFFFF' || color === '#FDE047' ? 'text-black' : 'text-white'"
              aria-hidden="true"
            />
          </span>
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" side="top" :to="portalTo" class="w-56 space-y-2.5 p-3" @click.stop>
        <div class="grid grid-cols-3 gap-1">
          <Button
            v-for="opt in [
              { id: 'scroll', label: t('interactions.danmakuModeScroll') },
              { id: 'top', label: t('interactions.danmakuModeTop') },
              { id: 'bottom', label: t('interactions.danmakuModeBottom') },
            ] as const"
            :key="opt.id"
            type="button"
            size="xs"
            :variant="mode === opt.id ? 'default' : 'outline'"
            @click="mode = opt.id"
          >
            {{ opt.label }}
          </Button>
        </div>
        <div class="grid grid-cols-8 gap-1.5">
          <button
            v-for="swatch in COLOR_SWATCHES"
            :key="swatch"
            type="button"
            class="size-5 cursor-pointer rounded-sm border transition-transform hover:scale-110"
            :class="color === swatch ? 'ring-2 ring-primary ring-offset-1 ring-offset-popover' : 'border-border/70'"
            :style="{ backgroundColor: swatch }"
            :aria-label="swatch"
            @click="color = swatch"
          />
        </div>
      </PopoverContent>
    </Popover>

    <Input
      v-model="text"
      type="text"
      maxlength="160"
      :placeholder="props.placeholder || t('interactions.danmakuPlaceholder')"
      class="h-7 flex-1 border-0 bg-transparent px-1.5 text-xs shadow-none focus-visible:ring-0"
      @focus="emit('focus-change', true)"
      @blur="emit('focus-change', false)"
      @keydown.stop
    />

    <Button
      type="submit"
      size="xs"
      :loading="sending"
      :disabled="!text.trim() || sending"
      class="h-7 shrink-0 px-2.5 text-xs"
    >
      <LuSend class="size-3 shrink-0" aria-hidden="true" />
      <span class="hidden sm:inline">{{ t('interactions.danmakuSend') }}</span>
    </Button>
  </form>
</template>
