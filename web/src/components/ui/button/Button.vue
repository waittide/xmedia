<script setup lang="ts">
import { computed, type HTMLAttributes } from 'vue'
import { RouterLink, type RouteLocationRaw } from 'vue-router'
import { Primitive, type PrimitiveProps } from 'reka-ui'
import { LuLoader2 } from 'vue-icons-plus/lu'
import { cn } from '@/lib/utils'
import { buttonVariants, type ButtonVariants } from '.'

interface Props extends PrimitiveProps {
  variant?: ButtonVariants['variant']
  size?: ButtonVariants['size']
  class?: HTMLAttributes['class']
  loading?: boolean
  disabled?: boolean
  type?: 'button' | 'submit' | 'reset'
  to?: RouteLocationRaw
  href?: string
}

const props = withDefaults(defineProps<Props>(), {
  as: 'button',
  type: 'button',
  loading: false,
  disabled: false,
})

const resolvedAs = computed(() => {
  if (props.to) return RouterLink
  if (props.href) return 'a'
  return props.as
})
</script>

<template>
  <Primitive
    data-slot="button"
    :as="resolvedAs"
    :as-child="asChild"
    :to="to"
    :href="href"
    :type="resolvedAs === 'button' ? type : undefined"
    :disabled="resolvedAs === 'button' ? (disabled || loading) : undefined"
    :aria-disabled="(disabled || loading) || undefined"
    :aria-busy="loading || undefined"
    :class="cn(buttonVariants({ variant, size }), (disabled || loading) && 'pointer-events-none opacity-50', props.class)"
  >
    <LuLoader2 v-if="loading" class="size-4 animate-spin" aria-hidden="true" />
    <slot />
  </Primitive>
</template>
