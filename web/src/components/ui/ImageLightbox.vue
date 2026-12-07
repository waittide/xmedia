<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuX } from 'vue-icons-plus/lu'
import { useEscapeStack } from '@/composables/useEscapeStack'
import { Button } from './button'

const props = withDefaults(
  defineProps<{
    src: string | null
    alt?: string
  }>(),
  {
    alt: '',
  },
)

const emit = defineEmits<{
  close: []
}>()

const { t } = useI18n()
const isOpen = computed(() => Boolean(props.src))

useEscapeStack().register(isOpen, () => emit('close'))
</script>

<template>
  <Teleport to="body">
    <Transition name="md-fade">
      <div
        v-if="src"
        role="dialog"
        aria-modal="true"
        :aria-label="alt || t('common.close')"
        class="fixed inset-0 z-[var(--z-modal)] flex cursor-zoom-out items-center justify-center bg-black/88 pt-[calc(var(--safe-area-top)+1rem)] pr-[calc(var(--safe-area-right)+1rem)] pb-[calc(var(--safe-area-bottom)+1rem)] pl-[calc(var(--safe-area-left)+1rem)] backdrop-blur-xs"
        @click="emit('close')"
      >
        <Button
          variant="secondary"
          size="icon"
          :aria-label="t('common.close')"
          class="fixed top-[calc(var(--safe-area-top)+1rem)] right-[calc(var(--safe-area-right)+1rem)] rounded-full shadow-md"
          @click.stop="emit('close')"
        >
          <LuX class="size-4" aria-hidden="true" />
        </Button>

        <img
          :src="src"
          :alt="alt"
          class="max-h-full max-w-full rounded-lg object-contain shadow-2xl select-none"
          @click.stop="emit('close')"
        />
      </div>
    </Transition>
  </Teleport>
</template>
