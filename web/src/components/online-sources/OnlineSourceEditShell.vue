<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuCheckCircle2,
  LuCopy,
  LuFlaskConical,
  LuLoader2,
  LuPlus,
  LuSave,
  LuX,
  LuXCircle,
} from 'vue-icons-plus/lu'
import { MdButton, MdDialog, MdSwitch, MdTextField } from '@/components/ui'
import { parseSourceGroups, serializeSourceGroups } from './sourceGroups'

const props = defineProps<{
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

const groupDraft = ref('')
const parsedGroups = computed(() => parseSourceGroups(props.groupName))

function commitGroupDraft(): void {
  const incoming = parseSourceGroups(groupDraft.value)
  if (incoming.length === 0) {
    groupDraft.value = ''
    return
  }
  const next = serializeSourceGroups([...parsedGroups.value, ...incoming])
  emit('update:groupName', next)
  groupDraft.value = ''
}

function handleGroupDraftInput(nextVal: string): void {
  if (/[,，、;；]/.test(nextVal)) {
    const parts = nextVal.split(/[,，、;；]/)
    const tail = parts.pop() ?? ''
    const completed = parseSourceGroups(parts.join(','))
    if (completed.length > 0) {
      emit('update:groupName', serializeSourceGroups([...parsedGroups.value, ...completed]))
    }
    groupDraft.value = tail
    return
  }
  groupDraft.value = nextVal
}

function removeGroupTag(target: string): void {
  const remaining = parsedGroups.value.filter((g) => g !== target)
  emit('update:groupName', serializeSourceGroups(remaining))
}

function handleSave(openDebugAfter: boolean): void {
  if (groupDraft.value.trim()) {
    commitGroupDraft()
  }
  emit('save', openDebugAfter)
}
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
            <div class="flex flex-col gap-2">
              <div class="flex items-end gap-1.5">
                <div class="min-w-0 flex-1">
                  <MdTextField
                    :model-value="groupDraft"
                    name="group_name"
                    size="sm"
                    :label="t('onlineSources.edit.groupLabel')"
                    :placeholder="t('onlineSources.edit.groupPlaceholder')"
                    :supporting-text="t('onlineSources.edit.groupHint')"
                    @update:model-value="handleGroupDraftInput"
                    @keydown.enter.prevent="commitGroupDraft"
                    @blur="commitGroupDraft"
                  />
                </div>
                <MdButton
                  v-if="groupDraft.trim()"
                  variant="tonal"
                  size="sm"
                  :icon="LuPlus"
                  class="mb-5 shrink-0"
                  @click="commitGroupDraft"
                >
                  {{ t('onlineSources.edit.addGroupBtn') }}
                </MdButton>
              </div>
              <div v-if="parsedGroups.length > 0" class="flex flex-wrap items-center gap-1.5">
                <span
                  v-for="grp in parsedGroups"
                  :key="grp"
                  class="text-label-medium inline-flex items-center gap-1 rounded-corner-full bg-secondary-container px-2.5 py-0.5 text-on-secondary-container"
                >
                  <span>{{ grp }}</span>
                  <button
                    type="button"
                    class="inline-flex h-4 w-4 cursor-pointer items-center justify-center rounded-full opacity-75 transition-opacity hover:opacity-100"
                    :aria-label="`${t('common.delete')} ${grp}`"
                    @click="removeGroupTag(grp)"
                  >
                    <LuX class="h-3 w-3" aria-hidden="true" />
                  </button>
                </span>
              </div>
            </div>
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
          @click="handleSave(true)"
        >
          {{ t('onlineSources.edit.saveAndDebugBtn') }}
        </MdButton>

        <MdButton
          variant="filled"
          :icon="LuSave"
          :loading="saving"
          :disabled="loading || Boolean(loadError) || !codeValidation.valid"
          @click="handleSave(false)"
        >
          {{ saving ? t('onlineSources.edit.savingBtn') : t('onlineSources.edit.saveBtn') }}
        </MdButton>
      </div>
    </template>
  </MdDialog>
</template>
