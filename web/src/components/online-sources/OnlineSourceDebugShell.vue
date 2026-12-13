<script setup lang="ts" generic="M extends string, Tab extends string">
import { computed, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuArrowRight,
  LuCheckCircle2,
  LuClock,
  LuCopy,
  LuFlaskConical,
  LuPlay,
  LuSquare,
  LuXCircle,
} from 'vue-icons-plus/lu'
import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  FormField,
  EmptyState,
  type SegmentedOption,
  Spinner,
  SimpleSelect,
  TabBar,
  type TabItem,
} from '@/components/ui'
import type { BaseSourceTestReportDto } from './types'

export interface DebugResultTabItem<T extends string = string> {
  id: T
  label: string
  icon: Component
  badge?: number
}

const props = withDefaults(
  defineProps<{
    open: boolean
    title: string
    subtitle?: string
    domainLabel: string
    mode: M
    modeOptions: readonly SegmentedOption<M>[]
    queryInput: string
    inputPlaceholder: string
    running: boolean
    requestError: string | null
    report: BaseSourceTestReportDto<M> | null
    activeTab: Tab
    timelineTabId: Tab
    resultTabs: DebugResultTabItem<Tab>[]
    hasQuickHint?: boolean
    stageToTab: (stage: string) => Tab
    /** Render as full-screen dialog (default: true). */
    fullscreen?: boolean
  }>(),
  {
    subtitle: undefined,
    hasQuickHint: false,
    fullscreen: true,
  },
)

const emit = defineEmits<{
  close: []
  'update:mode': [mode: M]
  'update:queryInput': [value: string]
  'update:activeTab': [tab: Tab]
  run: []
  stop: []
  'copy-report': []
}>()

const { t } = useI18n()

const totalDiagnosticsCount = computed(() => {
  if (!props.report) return 0
  const d = props.report.diagnostics
  return d.logs.length + d.toasts.length
})

const modeTabs = computed<TabItem<M>[]>(() =>
  props.modeOptions.map((opt) => ({
    value: opt.value,
    label: opt.label,
    icon: opt.icon,
    disabled: opt.disabled,
  })),
)

const resultMdTabs = computed<TabItem<Tab>[]>(() =>
  props.resultTabs.map((tab) => ({
    value: tab.id,
    label: tab.label,
    icon: tab.icon,
    badge:
      tab.id === props.timelineTabId
        ? totalDiagnosticsCount.value > 0
          ? totalDiagnosticsCount.value
          : undefined
        : tab.badge,
  })),
)
</script>

<template><Dialog :open="open" @update:open="(v: boolean) => { if (!v) { emit('close') } }"><DialogContent mobile-page class="flex flex-col sm:max-w-2xl" :class="(fullscreen) ? 'max-w-[96vw] w-[96vw] h-[92dvh] max-h-[92dvh] p-0 gap-0 overflow-hidden' : ''"><DialogHeader class="flex-row items-start justify-between gap-3 border-b border-border px-5 py-4 pr-10 shrink-0"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><span>{{ title }}</span></DialogTitle><DialogDescription class="truncate" :title="subtitle">{{ subtitle }}</DialogDescription></div><div v-if="report" class="flex shrink-0 items-center gap-1.5"><Button variant="secondary" @click="emit('copy-report')"><component :is="LuCopy" class="size-4 shrink-0" aria-hidden="true" />{{ t('onlineSources.debug.copyReportBtn') }}</Button></div></DialogHeader><div class="min-h-0 flex-1 overflow-y-auto"><div class="mx-auto flex w-full max-w-5xl flex-col gap-4">
      <!-- Mode Tabs + Input Controls --><div class="flex flex-col gap-3 rounded-lg bg-card p-4">
        <SimpleSelect :model-value="mode" :options="modeTabs" :aria-label="t('settings.debugMode')" @change="emit('update:mode', $event as M)" />
        <form class="flex items-center gap-2" @submit.prevent="emit('run')">
          <div class="min-w-0 flex-1">
            <FormField size="sm" :model-value="queryInput" type="search" clearable :placeholder="inputPlaceholder" @update:model-value="emit('update:queryInput', $event)" @clear="emit('update:queryInput', '')" />
          </div><Button variant="outline" v-if="running" type="button" @click="emit('stop')" class="text-destructive hover:text-destructive hover:bg-destructive/10 shrink-0"><component :is="LuSquare" class="size-4 shrink-0" aria-hidden="true" />{{ t('onlineSources.debug.stopBtn') }}</Button><Button v-else type="submit" class="shrink-0"><component :is="LuPlay" class="size-4 shrink-0" aria-hidden="true" />{{ t('onlineSources.debug.runBtn') }}</Button>
        </form><slot name="extra-controls" /><div v-if="hasQuickHint" class="flex flex-wrap items-center gap-1.5 text-[11px] font-medium">
          <span class="text-muted-foreground">
            {{ t('onlineSources.debug.quickHintLabel') }}
          </span><slot name="quick-hints" />
        </div>
      </div><!-- Request / Validation Error --><div
        v-if="requestError"
        role="alert"
        class="flex items-start gap-2.5 rounded-md bg-destructive/15 px-4 py-3 text-xs text-destructive"
      >
        <LuXCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" /><div class="min-w-0 flex-1 whitespace-pre-wrap break-all">{{ requestError }}</div>
      </div><!-- Running Skeleton --><div
        v-if="running && !report"
        class="flex flex-col items-center justify-center gap-3 rounded-lg bg-muted py-16 text-center"
      >
        <Spinner  /><p class="text-sm font-medium text-foreground">
          {{ t('onlineSources.debug.runningTitle') }}
        </p><p class="text-xs text-muted-foreground">
          {{ t('onlineSources.debug.runningHint') }}
        </p>
      </div><!-- Idle Empty State --><EmptyState
        v-else-if="!report && !running"
        :icon="LuFlaskConical"
        :title="t('onlineSources.debug.idleTitle', { domain: domainLabel })"
        :description="t('onlineSources.debug.idleHint')"
        class="rounded-lg bg-muted"
      >
      </EmptyState><!-- Debug Report --><template v-if="report">
        <div class="rounded-lg bg-muted p-4">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex flex-wrap items-center gap-2">
              <span
                class="text-xs font-medium inline-flex items-center gap-1.5 rounded-full px-3 py-1"
                :class="report.ok ? 'bg-success/15 text-success' : 'bg-destructive/15 text-destructive'"
              >
                <LuCheckCircle2 v-if="report.ok" class="h-3.5 w-3.5" aria-hidden="true" /><LuXCircle v-else class="h-3.5 w-3.5" aria-hidden="true" /><span>
                  {{
                    report.ok
                      ? t('onlineSources.debug.passedBadge')
                      : t('onlineSources.debug.failedBadge')
                  }}
                </span>
              </span><span
                class="text-[11px] font-medium inline-flex items-center gap-1 rounded-full bg-muted px-2.5 py-1 text-muted-foreground"
              >
                <LuClock class="h-3 w-3" aria-hidden="true" /><span class="tabular-nums">
                  {{ t('onlineSources.debug.elapsedMs', { ms: report.total_elapsed_ms }) }}
                </span>
              </span>
            </div><span
              :title="report.keyword"
              class="text-xs max-w-xs truncate text-muted-foreground"
            >
              {{ t('onlineSources.debug.inputLabel') }}
              <span class="font-mono text-foreground">{{ report.keyword }}</span>
            </span>
          </div><!-- Sample titles --><div
            v-if="report.sample_titles.length > 0"
            class="mt-3 flex flex-wrap items-center gap-1.5"
          >
            <span class="text-[11px] font-medium text-muted-foreground">
              {{ t('onlineSources.debug.sampleTitlesLabel') }}
            </span><span
              v-for="(sampleTitle, sIdx) in report.sample_titles"
              :key="`${sampleTitle}-${sIdx}`"
              class="text-[11px] font-medium rounded-full bg-secondary px-2.5 py-0.5 text-secondary-foreground"
            >
              {{ sampleTitle }}
            </span>
          </div><!-- Stage Steps Strip --><div class="mt-3 grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3">
            <details class="col-span-full space-y-2">
              <summary class="cursor-pointer py-2 text-sm font-medium">{{ t('settings.debugSteps') }}</summary>
              <button
                v-for="(step, idx) in report.steps"
                :key="`${step.stage}-${idx}`"
                type="button"
                class="flex w-full cursor-pointer items-start gap-2.5 rounded-md bg-card px-3 py-2.5 text-left transition-colors duration-150"
                :class="activeTab === stageToTab(step.stage) ? 'ring-1 ring-primary' : ''"
                @click="emit('update:activeTab', stageToTab(step.stage))"
              >
                <LuCheckCircle2
                  v-if="step.ok"
                  class="mt-0.5 h-4 w-4 shrink-0 text-success"
                  aria-hidden="true"
                /><LuXCircle
                  v-else
                  class="mt-0.5 h-4 w-4 shrink-0 text-destructive"
                  aria-hidden="true"
                /><div class="min-w-0 flex-1">
                  <div class="flex items-center justify-between gap-2">
                    <span class="text-xs font-medium text-foreground">
                      {{ step.label }}
                    </span><span class="text-[11px] font-medium shrink-0 font-mono tabular-nums text-muted-foreground">
                      {{ step.elapsed_ms }}ms
                    </span>
                  </div><p class="text-xs mt-0.5 truncate text-muted-foreground">
                    {{ step.summary }}
                  </p>
                </div>
              </button>
            </details>
          </div>
        </div><!-- Result Tabs --><TabBar :model-value="activeTab" :tabs="resultMdTabs" @update:model-value="emit('update:activeTab', $event)" /><!-- Timeline Tab --><div v-if="activeTab === timelineTabId" class="flex flex-col gap-3">
          <div
            v-for="(step, idx) in report.steps"
            :key="`${step.stage}-${idx}`"
            class="rounded-lg bg-muted p-4"
          >
            <div class="flex flex-wrap items-center justify-between gap-2">
              <div class="flex items-center gap-2">
                <span
                  class="text-[11px] font-medium flex h-5 w-5 items-center justify-center rounded-full tabular-nums"
                  :class="step.ok ? 'bg-success/15 text-success' : 'bg-destructive/15 text-destructive'"
                >
                  {{ idx + 1 }}
                </span><span class="text-sm font-medium text-foreground">
                  {{ step.label }}
                </span>
              </div><div class="flex items-center gap-2">
                <span class="text-[11px] font-medium font-mono tabular-nums text-muted-foreground">
                  {{ step.elapsed_ms }} ms
                </span><Button variant="ghost" @click="emit('update:activeTab', stageToTab(step.stage))"><span>{{ t('onlineSources.debug.inspectStepBtn') }}</span><template #trailing>
                    <LuArrowRight class="h-3.5 w-3.5" aria-hidden="true" />
                  </template></Button>
              </div>
            </div><p class="text-xs mt-2 text-foreground">
              {{ step.summary }}
            </p><div
              v-if="step.error"
              class="text-xs mt-2.5 rounded-md bg-destructive/15 px-3 py-2 font-mono whitespace-pre-wrap break-all text-destructive"
            >
              {{ step.error }}
            </div><div
              v-if="
                step.diagnostics.logs.length > 0 ||
                step.diagnostics.toasts.length > 0
              "
              class="text-[11px] font-medium mt-2.5 space-y-1.5 rounded-md bg-card p-3 font-mono"
            >
              <div
                v-for="(toast, ti) in step.diagnostics.toasts"
                :key="`toast-${ti}`"
                class="text-primary"
              >
                [toast] {{ toast }}
              </div><div
                v-for="(log, li) in step.diagnostics.logs"
                :key="`log-${li}`"
                class="whitespace-pre-wrap break-all text-muted-foreground"
              >
                [log] {{ log }}
              </div>
            </div>
          </div>
        </div><slot v-else name="tab-content" />
      </template>
    </div></div></DialogContent></Dialog></template>
