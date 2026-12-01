<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuX } from 'vue-icons-plus/lu'
import { useEscapeStack } from '@/composables/useEscapeStack'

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
    <Transition
      enter-active-class="transition-opacity duration-150 ease-standard"
      leave-active-class="transition-opacity duration-120 ease-standard"
      enter-from-class="opacity-0"
      leave-to-class="opacity-0"
    >
      <div
        v-if="src"
        role="dialog"
        aria-modal="true"
        :aria-label="alt || t('common.close')"
        class="fixed inset-0 z-[var(--z-modal)] flex cursor-zoom-out items-center justify-center bg-black/88 p-4 backdrop-blur-[2px]"
        @click="emit('close')"
      >
        <button
          type="button"
          :aria-label="t('common.close')"
          class="fixed top-[calc(var(--safe-area-top)+1rem)] right-4 flex h-11 w-11 cursor-pointer items-center justify-center rounded-corner-full bg-surface-container-highest/90 text-on-surface shadow-elevation-2 transition-colors hover:bg-surface-container-highest"
          @click.stop="emit('close')"
        >
          <LuX class="h-5 w-5" aria-hidden="true" />
        </button>

        <img
          :src="src"
          :alt="alt"
          class="max-h-full max-w-full rounded-corner-md object-contain shadow-elevation-3 select-none"
          @click.stop="emit('close')"
        />
      </div>
    </Transition>
  </Teleport>
</template>
