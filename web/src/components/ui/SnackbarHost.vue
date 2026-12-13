<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { LuAlertCircle, LuLoader2, LuX } from 'vue-icons-plus/lu'
import { useSnackbarStore } from '@/stores/snackbar'
import { Button } from './button'

const { t } = useI18n()
const snackbar = useSnackbarStore()
</script>

<template>
  <Teleport to="body">
    <div
      class="snackbar-host pointer-events-none fixed inset-x-0 bottom-[max(calc(var(--md-snackbar-bottom,5.75rem)+var(--safe-area-bottom)),calc(var(--keyboard-inset,0px)+0.75rem))] z-[var(--z-snackbar)] flex justify-center px-4 sm:justify-end sm:pr-6"
    >
      <Transition name="md-snackbar" mode="out-in">
        <div
          v-if="snackbar.current"
          :key="snackbar.current.id"
          role="status"
          aria-live="polite"
          class="pointer-events-auto flex max-w-full gap-2.5 overflow-hidden wrap-anywhere rounded-lg border py-3 pr-2.5 pl-4 shadow-lg"
          :class="[
            snackbar.current.message.includes('\n')
              ? 'max-w-xl items-start'
              : 'min-h-11 max-w-md items-center',
            snackbar.current.tone === 'error'
              ? 'border-destructive/40 bg-background text-destructive'
              : 'border-border bg-popover text-popover-foreground',
          ]"
        >
          <LuAlertCircle
            v-if="snackbar.current.tone === 'error'"
            class="size-4 shrink-0 text-destructive"
            :class="snackbar.current.message.includes('\n') ? 'mt-0.5' : ''"
            aria-hidden="true"
          />

          <div
            v-if="snackbar.current.message.includes('\n')"
            class="max-h-40 min-w-0 flex-1 overflow-y-auto font-mono text-xs whitespace-pre-wrap break-words [tab-size:2]"
          >
            {{ snackbar.current.message }}
          </div>
          <span v-else class="min-w-0 flex-1 text-sm">{{ snackbar.current.message }}</span>

          <Button
            v-if="snackbar.current.actionLabel"
            size="xs"
            variant="secondary"
            :disabled="snackbar.runningAction"
            @click="snackbar.triggerAction()"
          >
            <LuLoader2 v-if="snackbar.runningAction" class="size-3.5 animate-spin" aria-hidden="true" />
            <span>{{ snackbar.current.actionLabel }}</span>
          </Button>

          <Button
            size="icon-xs"
            variant="ghost"
            :aria-label="t('common.close')"
            @click="snackbar.dismiss()"
          >
            <LuX class="size-3.5" aria-hidden="true" />
          </Button>
        </div>
      </Transition>
    </div>
  </Teleport>
</template>

<style>
body:has([data-mobile-page] > :is([data-slot="dialog-footer"], [data-slot="sheet-footer"])) .snackbar-host {
  bottom: calc(var(--keyboard-inset) + var(--safe-area-bottom) + 4.75rem);
}

@media (max-width: 599.98px) {
  body:has([data-slot="sheet-content"][data-state="open"]:not([data-mobile-page])) .snackbar-host {
    top: calc(var(--safe-area-top) + 0.5rem);
    bottom: auto;
  }
}
</style>
