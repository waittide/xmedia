<script setup lang="ts">
import {
  Button,
  FormField,
  SegmentedControl,
} from '@/components/ui'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuReplace, LuReplaceAll, LuX } from 'vue-icons-plus/lu'
defineProps<{
  findQuery: string
  replaceQuery: string
  findScope: 'chapter' | 'book'
  findCaseSensitive: boolean
  findUseRegex: boolean
  searchMatchSummary: string
}>()

const emit = defineEmits<{
  'update:findQuery': [value: string]
  'update:replaceQuery': [value: string]
  'update:findScope': [scope: 'chapter' | 'book']
  'update:findCaseSensitive': [value: boolean]
  'update:findUseRegex': [value: boolean]
  replaceSingle: []
  replaceAll: []
  close: []
}>()

const { t } = useI18n()

const scopeOptions = computed(
  () =>
    [
      { value: 'chapter', label: t('tool.bookEditor.find.scopeChapter') },
      { value: 'book', label: t('tool.bookEditor.find.scopeBook') },
    ] as const,
)

const findFieldRef = ref<InstanceType<typeof FormField> | null>(null)

function focusFind(): void {
  findFieldRef.value?.focus()
}

defineExpose({ focusFind })
</script>

<template><div
    class="flex shrink-0 flex-wrap items-center gap-2 bg-muted px-4 py-2"
  >
    <div class="w-48">
      <FormField size="sm" ref="findFieldRef" :model-value="findQuery" :label="t('tool.bookEditor.find.findLabel')" @update:model-value="emit('update:findQuery', $event)" />
    </div><div class="w-48">
      <FormField size="sm" :model-value="replaceQuery" :label="t('tool.bookEditor.find.replaceLabel')" @update:model-value="emit('update:replaceQuery', $event)" />
    </div><SegmentedControl size="sm" :model-value="findScope" :options="scopeOptions" @update:model-value="emit('update:findScope', $event)" /><Button size="xs" :variant="(findCaseSensitive) ? 'default' : 'outline'" :title="t('tool.bookEditor.find.caseSensitive')" @click="emit('update:findCaseSensitive', !findCaseSensitive)" class="h-7 rounded-md text-xs"><span>Aa</span></Button><Button size="xs" :variant="(findUseRegex) ? 'default' : 'outline'" :title="t('tool.bookEditor.find.useRegex')" @click="emit('update:findUseRegex', !findUseRegex)" class="h-7 rounded-md text-xs"><span>.*</span></Button><span v-if="findQuery" class="font-mono text-[11px] font-medium text-muted-foreground">
      {{ searchMatchSummary }}
    </span><div class="ml-auto flex items-center gap-1.5">
      <Button variant="outline" :disabled="!findQuery" @click="emit('replaceSingle')"><LuReplace class="h-3.5 w-3.5" /><span>{{ t('tool.bookEditor.find.replaceCurrent') }}</span></Button><Button :disabled="!findQuery" @click="emit('replaceAll')"><LuReplaceAll class="h-3.5 w-3.5" /><span>{{ t('tool.bookEditor.find.replaceAll') }}</span></Button><Button variant="ghost" size="icon-sm" :aria-label="t('tool.bookEditor.find.closeAria')" @click="emit('close')"><LuX class="h-4 w-4" /></Button>
    </div>
  </div></template>
