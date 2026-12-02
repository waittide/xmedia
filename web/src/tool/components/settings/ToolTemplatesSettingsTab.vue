<script setup lang="ts">
import {
  Button,
  FormField,
} from '@/components/ui'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuRotateCcw, LuSave } from 'vue-icons-plus/lu'
import type { MediaKind } from '@/types/api'
import { toolApi } from '../../api'
import { DEFAULT_RENAME_TEMPLATES, DOMAIN_RENAME_TEMPLATE_SPECS } from '../../templates'
import type { PublicSettingsDto, RenameTemplatesDto } from '../../types'

const props = defineProps<{
  settings: PublicSettingsDto | null
  domainSubTab: MediaKind
}>()

const emit = defineEmits<{
  updated: [settings: PublicSettingsDto]
  error: [message: string | null]
  saved: []
}>()

const { t } = useI18n()

const domainLabel = computed(() => t(`tool.domains.${props.domainSubTab}`))
const domainTokenExamples = DOMAIN_RENAME_TEMPLATE_SPECS

const templates = ref<RenameTemplatesDto>({ ...DEFAULT_RENAME_TEMPLATES })
const saving = ref(false)

watch(
  () => props.settings,
  (s) => {
    if (!s) return
    templates.value = { ...s.rename_templates }
  },
  { immediate: true },
)

function resetDomainTemplates(dom: MediaKind): void {
  if (dom === 'book') templates.value.book = DEFAULT_RENAME_TEMPLATES.book
  else if (dom === 'comic') templates.value.comic = DEFAULT_RENAME_TEMPLATES.comic
  else if (dom === 'music') templates.value.music = DEFAULT_RENAME_TEMPLATES.music
  else {
    templates.value.video_movie = DEFAULT_RENAME_TEMPLATES.video_movie
    templates.value.video_episode = DEFAULT_RENAME_TEMPLATES.video_episode
  }
}

async function handleSaveSettings(): Promise<void> {
  saving.value = true
  emit('error', null)
  try {
    const next = await toolApi.updateSettings({
      rename_templates: { ...templates.value },
    })
    emit('updated', next)
    emit('saved')
  } catch (err) {
    emit('error', err instanceof Error ? err.message : String(err))
  } finally {
    saving.value = false
  }
}
</script>

<template><section class="rounded-lg border border-border bg-card space-y-4 p-6">
    <div class="flex flex-wrap items-start justify-between gap-3">
      <div>
        <h2 class="text-sm font-medium text-foreground">
          {{ t('tool.settings.templates.title', { domain: domainLabel }) }}
        </h2><p class="text-xs mt-1 text-muted-foreground">
          {{
            t('tool.settings.templates.descPrefix', {
              spec: domainTokenExamples[domainSubTab].spec,
            })
          }}
          <code class="font-mono text-primary">:2</code>
          {{ t('tool.settings.templates.zeroPadHint') }}
          <code class="font-mono text-primary">&lt;...&gt;</code>
          {{ t('tool.settings.templates.conditionalHint') }}
        </p>
      </div><Button variant="outline" @click="resetDomainTemplates(domainSubTab)"><component :is="LuRotateCcw" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.settings.templates.resetDefault') }}</Button>
    </div><template v-if="domainSubTab === 'book'">
      <FormField v-model="templates.book" :label="t('tool.settings.templates.bookTemplateLabel')" />
    </template><template v-else-if="domainSubTab === 'comic'">
      <FormField v-model="templates.comic" :label="t('tool.settings.templates.comicTemplateLabel')" />
    </template><template v-else-if="domainSubTab === 'music'">
      <FormField v-model="templates.music" :label="t('tool.settings.templates.musicTemplateLabel')" />
    </template><template v-else>
      <div class="space-y-4">
        <FormField v-model="templates.video_movie" :label="t('tool.settings.templates.movieTemplateLabel')" /><FormField v-model="templates.video_episode" :label="t('tool.settings.templates.episodeTemplateLabel')" />
      </div>
    </template><div class="space-y-2 rounded-lg bg-background p-4">
      <div class="flex flex-wrap items-center gap-1.5">
        <span class="text-xs font-medium text-muted-foreground">
          {{ t('tool.settings.templates.availableTokens') }}
        </span><code
          v-for="tok in domainTokenExamples[domainSubTab].tokens"
          :key="tok"
          class="text-[11px] font-medium rounded-sm bg-muted px-2 py-0.5 font-mono text-primary"
        >
          {{ tok }}
        </code>
      </div><p class="text-xs font-mono text-muted-foreground">
        {{
          t('tool.settings.templates.sampleOutput', {
            sample: domainTokenExamples[domainSubTab].sample,
          })
        }}
      </p>
    </div><div class="flex justify-end pt-1">
      <Button :loading="saving" @click="handleSaveSettings"><component :is="LuSave" v-if="!(saving)" class="size-4 shrink-0" aria-hidden="true" />{{ saving ? t('tool.common.saving') : t('tool.settings.templates.saveTemplates') }}</Button>
    </div>
  </section></template>
