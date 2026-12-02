<script setup lang="ts">
import {
  Button,
  Checkbox,
} from '@/components/ui'
import { useI18n } from 'vue-i18n'
import { LuSave, LuSkipForward } from 'vue-icons-plus/lu'
defineProps<{
  organizeAfterSave: boolean
  canSaveMetadata: boolean
  saving: boolean
  hasNext: boolean
}>()

const emit = defineEmits<{
  'update:organizeAfterSave': [value: boolean]
  save: []
  saveAndNext: []
}>()

const { t } = useI18n()
</script>

<template><div class="flex w-full items-center justify-between gap-2">
    <label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox :model-value="organizeAfterSave" :disabled="!canSaveMetadata || saving" @update:model-value="emit('update:organizeAfterSave', $event)" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.inspector.saveAndArchive') }}</span></span></label><div class="flex shrink-0 items-center gap-2">
      <Button variant="secondary" size="icon" :title="t('tool.inspector.saveAndNext')" v-if="hasNext" :disabled="!canSaveMetadata || saving" :aria-label="t('tool.inspector.saveAndNext')" @click="emit('saveAndNext')"><component :is="LuSkipForward" class="size-4" aria-hidden="true" /></Button><Button :loading="saving" :disabled="!canSaveMetadata" :title="t('tool.inspector.shortcutsHint')" @click="emit('save')"><component :is="LuSave" v-if="!(saving)" class="size-4 shrink-0" aria-hidden="true" />{{ saving ? t('tool.actions.saving') : t('tool.actions.save') }}</Button>
    </div>
  </div></template>
