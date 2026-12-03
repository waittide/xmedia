<script setup lang="ts">
import { ref, watch, type Component, type StyleValue } from 'vue'

const props = withDefaults(
  defineProps<{
    src?: string | null
    alt?: string
    aspectClass?: string
    aspectStyle?: StyleValue
    rounded?: string
    bgClass?: string
    imgClass?: string
    loading?: 'lazy' | 'eager'
    fallbackIcon?: Component
    fallbackIconClass?: string
  }>(),
  {
    src: null,
    alt: '',
    aspectClass: 'aspect-square',
    aspectStyle: undefined,
    rounded: 'rounded-lg',
    bgClass: 'bg-muted',
    imgClass: 'h-full w-full object-cover',
    loading: 'lazy',
    fallbackIcon: undefined,
    fallbackIconClass: 'h-2/5 w-2/5 text-muted-foreground/45',
  },
)

const loaded = ref(false)
const failed = ref(false)

watch(
  () => props.src,
  () => {
    loaded.value = false
    failed.value = false
  },
)
</script>

<template>
  <div
    class="relative block overflow-hidden select-none"
    :class="[aspectClass, rounded, bgClass]"
    :style="aspectStyle"
  >
    <div
      v-if="!src || failed || !loaded"
      class="pointer-events-none absolute inset-0 flex items-center justify-center"
    >
      <slot name="fallback">
        <component :is="fallbackIcon" v-if="fallbackIcon" :class="fallbackIconClass" />
      </slot>
    </div>
    <img
      v-if="src && !failed"
      :src="src"
      :alt="alt"
      :loading="loading"
      decoding="async"
      class="absolute inset-0 block transition-opacity duration-200"
      :class="[imgClass, loaded ? 'opacity-100' : 'opacity-0']"
      @load="loaded = true"
      @error="failed = true"
    />
    <slot />
  </div>
</template>
