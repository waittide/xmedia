<script setup lang="ts">
import { nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useDialogStore } from '@/stores/dialog'
import { Button } from './button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from './dialog'
import { Input } from './input'

const { t } = useI18n()
const dialogStore = useDialogStore()
const promptInputRef = ref<InstanceType<typeof Input> | null>(null)

watch(
  () => dialogStore.active,
  async (val) => {
    if (val?.mode === 'prompt') {
      await nextTick()
      promptInputRef.value?.focus()
      promptInputRef.value?.select()
    }
  },
  { immediate: true },
)
</script>

<template>
  <Dialog
    :open="Boolean(dialogStore.active)"
    @update:open="(val) => { if (!val) dialogStore.cancel() }"
  >
    <DialogContent
      v-if="dialogStore.active"
      :show-close-button="false"
      z-class="z-[var(--z-confirm)]"
      class="max-w-sm"
    >
      <form class="flex flex-col gap-4" @submit.prevent="dialogStore.submit()">
        <DialogHeader>
          <DialogTitle v-if="dialogStore.active.title">
            {{ dialogStore.active.title }}
          </DialogTitle>
          <DialogDescription v-if="dialogStore.active.message">
            {{ dialogStore.active.message }}
          </DialogDescription>
        </DialogHeader>

        <Input
          v-if="dialogStore.active.mode === 'prompt'"
          ref="promptInputRef"
          v-model="dialogStore.inputValue"
          :placeholder="dialogStore.active.placeholder"
          :aria-label="dialogStore.active.placeholder || dialogStore.active.title || t('common.confirm')"
        />

        <DialogFooter>
          <Button type="button" variant="outline" @click="dialogStore.cancel()">
            {{ dialogStore.active.cancelText || t('common.cancel') }}
          </Button>
          <Button
            type="submit"
            :variant="dialogStore.active.danger ? 'destructive' : 'default'"
          >
            {{
              dialogStore.active.confirmText ||
              (dialogStore.active.danger ? t('common.delete') : t('common.confirm'))
            }}
          </Button>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>
