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
import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FormField,
  Switch,
} from '@/components/ui'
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

<template><Dialog :open="open" :disable-close="saving" @update:open="(v: boolean) => { if (!v) { emit('close') } }"><DialogContent mobile-page :disable-close="saving" class="flex flex-col max-w-[96vw] w-[96vw] h-[92dvh] max-h-[92dvh] p-0 gap-0 overflow-hidden"><DialogHeader class="flex-row items-start justify-between gap-3 border-b border-border px-5 py-4 pr-10 shrink-0"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><span>{{ title }}</span></DialogTitle><DialogDescription>{{ subtitle }}</DialogDescription></div></DialogHeader><div class="min-h-0 flex-1 overflow-y-auto"><div class="mx-auto flex w-full max-w-4xl flex-col gap-4">
      <div
        v-if="loading"
        class="text-sm flex items-center justify-center gap-2 py-20 text-muted-foreground"
      >
        <LuLoader2 class="h-4 w-4 animate-spin" aria-hidden="true" /><span>{{ t('onlineSources.edit.loading', { domain: domainLabel }) }}</span>
      </div><div
        v-else-if="loadError"
        role="alert"
        class="text-xs rounded-lg bg-destructive/15 px-4 py-3 text-destructive"
      >
        {{ loadError }}
      </div><div v-else class="flex flex-col gap-4 pt-1">
        <section class="flex flex-col gap-3.5 rounded-lg bg-muted p-4 sm:p-5">
          <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
            <div class="flex flex-col gap-2">
              <div class="flex items-end gap-1.5">
                <div class="min-w-0 flex-1">
                  <FormField size="sm" :hint="t('onlineSources.edit.groupHint')" :model-value="groupDraft" name="group_name" :label="t('onlineSources.edit.groupLabel')" :placeholder="t('onlineSources.edit.groupPlaceholder')" @update:model-value="handleGroupDraftInput" @keydown.enter.prevent="commitGroupDraft" @blur="commitGroupDraft" />
                </div><Button variant="secondary" size="sm" v-if="groupDraft.trim()" @click="commitGroupDraft" class="mb-5 shrink-0"><component :is="LuPlus" class="size-4 shrink-0" aria-hidden="true" />{{ t('onlineSources.edit.addGroupBtn') }}</Button>
              </div><div v-if="parsedGroups.length > 0" class="flex flex-wrap items-center gap-1.5">
                <span
                  v-for="grp in parsedGroups"
                  :key="grp"
                  class="text-xs font-medium inline-flex items-center gap-1 rounded-full bg-secondary px-2.5 py-0.5 text-secondary-foreground"
                >
                  <span>{{ grp }}</span><button
                    type="button"
                    class="inline-flex h-4 w-4 cursor-pointer items-center justify-center rounded-full opacity-75 transition-opacity hover:opacity-100"
                    :aria-label="`${t('common.delete')} ${grp}`"
                    @click="removeGroupTag(grp)"
                  >
                    <LuX class="h-3 w-3" aria-hidden="true" />
                  </button>
                </span>
              </div>
            </div><FormField size="sm" :model-value="weight" name="weight" type="number" :label="t('onlineSources.edit.weightLabel')" @update:model-value="emit('update:weight', $event)" />
          </div><div class="flex items-center gap-4 pt-1">
            <label class="inline-flex cursor-pointer items-center gap-2.5 text-sm font-medium text-foreground"><Switch :model-value="enabled" @update:model-value="emit('update:enabled', $event)" /><span>{{ t('onlineSources.edit.enabledSwitch') }}</span></label>
          </div>
        </section><section class="flex flex-col gap-3 rounded-lg bg-muted p-4">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <span class="text-sm font-medium text-foreground">
                {{ t('onlineSources.edit.jsTitle') }}
              </span><span
                v-if="codeValidation.valid"
                class="text-[11px] font-medium inline-flex items-center gap-1 rounded-full bg-success/15 px-2.5 py-0.5 text-success"
              >
                <LuCheckCircle2 class="h-3.5 w-3.5" aria-hidden="true" /><span>ES Module</span>
              </span><span
                v-else
                class="text-[11px] font-medium inline-flex items-center gap-1 rounded-full bg-destructive/15 px-2.5 py-0.5 text-destructive"
              >
                <LuXCircle class="h-3.5 w-3.5" aria-hidden="true" /><span>{{ t('onlineSources.edit.jsonInvalid') }}</span>
              </span>
            </div><div class="flex items-center gap-2">
              <Button variant="outline" @click="emit('copy-code')"><component :is="LuCopy" class="size-4 shrink-0" aria-hidden="true" />{{ t('onlineSources.edit.copyJsonBtn') }}</Button>
            </div>
          </div><p
            v-if="!codeValidation.valid && codeValidation.error"
            role="alert"
            class="text-xs text-destructive"
          >
            {{ codeValidation.error }}
          </p><FormField :model-value="codeText" multiline :rows="22" :aria-label="t('onlineSources.edit.jsTitle')" input-class="font-mono text-xs leading-relaxed" @update:model-value="emit('update:codeText', $event)" />
        </section>
      </div>
    </div></div><DialogFooter class="border-t border-border px-5 py-3.5 shrink-0"><div class="flex w-full flex-wrap items-center justify-end gap-2">
        <Button variant="ghost" :disabled="saving" @click="emit('close')">{{ t('common.cancel') }}</Button><Button variant="secondary" :loading="saving" :disabled="loading || Boolean(loadError) || !codeValidation.valid" @click="handleSave(true)"><component :is="LuFlaskConical" v-if="!(saving)" class="size-4 shrink-0" aria-hidden="true" />{{ t('onlineSources.edit.saveAndDebugBtn') }}</Button><Button :loading="saving" :disabled="loading || Boolean(loadError) || !codeValidation.valid" @click="handleSave(false)"><component :is="LuSave" v-if="!(saving)" class="size-4 shrink-0" aria-hidden="true" />{{ saving ? t('onlineSources.edit.savingBtn') : t('onlineSources.edit.saveBtn') }}</Button>
      </div></DialogFooter></DialogContent></Dialog></template>
