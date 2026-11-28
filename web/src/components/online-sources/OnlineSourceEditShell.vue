<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import {
  LuCheckCircle2,
  LuCopy,
  LuFlaskConical,
  LuLoader2,
  LuSave,
  LuXCircle,
} from 'vue-icons-plus/lu'
import { MdButton, MdDialog, MdSwitch, MdTextField } from '@/components/ui'

defineProps<{
  open: boolean
  title: string
  subtitle?: string
  domainLabel: string
  loading: boolean
  saving: boolean
  loadError: string | null
  codeText: string
  groupName: string
  weight: string
  enabled: boolean
  codeValidation: { valid: boolean; error: string | null }
}>()

const emit = defineEmits<{
  close: []
  'update:codeText': [value: string]
  'update:groupName': [value: string]
  'update:weight': [value: string]
  'update:enabled': [value: boolean]
  'copy-code': []
  save: [openDebugAfter: boolean]
}>()

const { t } = useI18n()
</script>

<template>
  <MdDialog
    :open="open"
    :title="title"
    :subtitle="subtitle"
    fullscreen
    @close="emit('close')"
  >
    <div class="mx-auto flex w-full max-w-4xl flex-col gap-4">
      <div
        v-if="loading"
        class="text-body-medium flex items-center justify-center gap-2 py-20 text-on-surface-variant"
      >
        <LuLoader2 class="h-4 w-4 animate-spin" aria-hidden="true" />
        <span>{{ t('onlineSources.edit.loading', { domain: domainLabel }) }}</span>
      </div>

      <div
        v-else-if="loadError"
        role="alert"
        class="text-body-small rounded-corner-lg bg-error-container px-4 py-3 text-on-error-container"
      >
        {{ loadError }}
      </div>

      <div v-else class="flex flex-col gap-4 pt-1">
        <section class="flex flex-col gap-3.5 rounded-corner-lg bg-surface-container p-4 sm:p-5">
          <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
            <MdTextField
              :model-value="groupName"
              name="group_name"
              size="sm"
              :label="t('onlineSources.edit.groupLabel')"
              :placeholder="t('onlineSources.edit.groupPlaceholder')"
              @update:model-value="emit('update:groupName', $event)"
            />
            <MdTextField
              :model-value="weight"
              name="weight"
              size="sm"
              type="number"
              :label="t('onlineSources.edit.weightLabel')"
              @update:model-value="emit('update:weight', $event)"
            />
          </div>
          <div class="flex items-center gap-4 pt-1">
            <MdSwitch
              :model-value="enabled"
              :label="t('onlineSources.edit.enabledSwitch')"
              @update:model-value="emit('update:enabled', $event)"
            />
          </div>
        </section>

        <section class="flex flex-col gap-3 rounded-corner-lg bg-surface-container p-4">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <span class="text-title-small text-on-surface">
                {{ t('onlineSources.edit.jsTitle') }}
              </span>
              <span
                v-if="codeValidation.valid"
                class="text-label-small inline-flex items-center gap-1 rounded-corner-full bg-success-container px-2.5 py-0.5 text-on-success-container"
              >
                <LuCheckCircle2 class="h-3.5 w-3.5" aria-hidden="true" />
                <span>ES Module</span>
              </span>
              <span
                v-else
                class="text-label-small inline-flex items-center gap-1 rounded-corner-full bg-error-container px-2.5 py-0.5 text-on-error-container"
              >
                <LuXCircle class="h-3.5 w-3.5" aria-hidden="true" />
                <span>Invalid</span>
              </span>
            </div>

            <div class="flex items-center gap-2">
              <MdButton
                variant="outlined"
                :icon="LuCopy"
                @click="emit('copy-code')"
              >
                {{ t('onlineSources.edit.copyJsonBtn') }}
              </MdButton>
            </div>
          </div>

          <p
            v-if="!codeValidation.valid && codeValidation.error"
            role="alert"
            class="text-body-small text-error"
          >
            {{ codeValidation.error }}
          </p>

          <MdTextField
            :model-value="codeText"
            multiline
            :rows="22"
            :aria-label="t('onlineSources.edit.jsTitle')"
            input-class="font-mono text-xs leading-relaxed"
            @update:model-value="emit('update:codeText', $event)"
          />
        </section>
      </div>
    </div>

    <template #footer>
      <div class="flex w-full flex-wrap items-center justify-end gap-2">
        <MdButton
          variant="text"
          :disabled="saving"
          @click="emit('close')"
        >
          {{ t('common.cancel') }}
        </MdButton>

        <MdButton
          variant="tonal"
          :icon="LuFlaskConical"
          :loading="saving"
          :disabled="loading || Boolean(loadError) || !codeValidation.valid"
          @click="emit('save', true)"
        >
          {{ t('onlineSources.edit.saveAndDebugBtn') }}
        </MdButton>

        <MdButton
          variant="filled"
          :icon="LuSave"
          :loading="saving"
          :disabled="loading || Boolean(loadError) || !codeValidation.valid"
          @click="emit('save', false)"
        >
          {{ saving ? t('onlineSources.edit.savingBtn') : t('onlineSources.edit.saveBtn') }}
        </MdButton>
      </div>
    </template>
  </MdDialog>
</template>
