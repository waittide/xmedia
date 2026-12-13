<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { AccordionRoot } from 'reka-ui'
import SettingsSection from '@/components/ui/SettingsSection.vue'
import { LuSlidersHorizontal } from 'vue-icons-plus/lu'
import type { DanmakuSettings } from '@/api/interactions'
import {
  AppSlider,
  Button,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Switch,
} from '@/components/ui'

const props = withDefaults(
  defineProps<{
    modelValue: DanmakuSettings
    open?: boolean
    portalTo?: string | HTMLElement
    side?: 'top' | 'bottom' | 'left' | 'right'
    count?: number
  }>(),
  {
    open: undefined,
    portalTo: undefined,
    side: 'top',
    count: 0,
  },
)

const emit = defineEmits<{
  'update:modelValue': [value: DanmakuSettings]
  'update:open': [value: boolean]
}>()

const { t } = useI18n()

function patch(partial: Partial<DanmakuSettings>): void {
  emit('update:modelValue', { ...props.modelValue, ...partial })
}
</script>

<template>
  <Popover :open="open" @update:open="emit('update:open', $event)">
    <PopoverTrigger as-child>
      <Button
        variant="ghost"
        size="icon-sm"
        :title="t('interactions.danmakuSettings')"
        :aria-label="t('interactions.danmakuSettings')"
        @click.stop
      >
        <LuSlidersHorizontal class="size-4" aria-hidden="true" />
      </Button>
    </PopoverTrigger>
    <PopoverContent
      align="end"
      :side="side"
      :to="portalTo"
      class="w-72 space-y-3.5 p-3.5 text-xs"
      @click.stop
    >
      <div class="flex items-center justify-between gap-2">
        <div>
          <p class="text-sm font-semibold text-foreground">
            {{ t('interactions.danmakuSettings') }}
          </p>
          <p v-if="count > 0" class="text-[11px] text-muted-foreground tabular-nums">
            {{ t('interactions.danmakuCount', { count }) }}
          </p>
        </div>
        <Switch
          :model-value="modelValue.enabled"
          :aria-label="t('interactions.danmakuOn')"
          @update:model-value="patch({ enabled: $event })"
        />
      </div>

      <!-- Opacity -->
      <div class="space-y-1">
        <div class="flex items-center justify-between text-muted-foreground">
          <span>{{ t('interactions.danmakuOpacity') }}</span>
          <span class="font-mono tabular-nums">{{ Math.round(modelValue.opacity * 100) }}%</span>
        </div>
        <AppSlider
          :model-value="modelValue.opacity"
          :min="0.25"
          :max="1"
          :step="0.05"
          :commit-on-release="false"
          :always-show-thumb="false"
          :aria-label="t('interactions.danmakuOpacity')"
          @update:model-value="patch({ opacity: $event })"
        />
      </div>

      <!-- Font Size -->
      <div class="space-y-1">
        <div class="flex items-center justify-between text-muted-foreground">
          <span>{{ t('interactions.danmakuFontSize') }}</span>
          <span class="font-mono tabular-nums">{{ Math.round(modelValue.fontSize) }}px</span>
        </div>
        <AppSlider
          :model-value="modelValue.fontSize"
          :min="12"
          :max="28"
          :step="1"
          :commit-on-release="false"
          :always-show-thumb="false"
          :aria-label="t('interactions.danmakuFontSize')"
          @update:model-value="patch({ fontSize: $event })"
        />
      </div>

      <AccordionRoot type="single" collapsible class="divide-y rounded-lg border">
        <SettingsSection value="display" :title="t('interactions.danmakuDisplay')">
          <!-- Display Area -->
          <div class="space-y-1">
            <div class="flex items-center justify-between text-muted-foreground">
              <span>{{ t('interactions.danmakuArea') }}</span>
              <span class="font-mono tabular-nums">{{ Math.round(modelValue.areaRatio * 100) }}%</span>
            </div>
            <AppSlider
              :model-value="modelValue.areaRatio"
              :min="0.25"
              :max="1"
              :step="0.05"
              :commit-on-release="false"
              :always-show-thumb="false"
              :aria-label="t('interactions.danmakuArea')"
              @update:model-value="patch({ areaRatio: $event })"
            />
          </div>

          <!-- Speed -->
          <div class="space-y-1">
            <div class="flex items-center justify-between text-muted-foreground">
              <span>{{ t('interactions.danmakuSpeed') }}</span>
              <span class="font-mono tabular-nums">{{ modelValue.speed.toFixed(1) }}x</span>
            </div>
            <AppSlider
              :model-value="modelValue.speed"
              :min="0.6"
              :max="1.8"
              :step="0.1"
              :commit-on-release="false"
              :always-show-thumb="false"
              :aria-label="t('interactions.danmakuSpeed')"
              @update:model-value="patch({ speed: $event })"
            />
          </div>

          <!-- Density -->
          <div class="space-y-1.5">
            <span class="text-muted-foreground">{{ t('interactions.danmakuDensity') }}</span>
            <div class="grid grid-cols-3 gap-1">
              <Button
                v-for="opt in [
                  { id: 'low', label: t('interactions.danmakuDensityLow') },
                  { id: 'medium', label: t('interactions.danmakuDensityMedium') },
                  { id: 'high', label: t('interactions.danmakuDensityHigh') },
                ] as const"
                :key="opt.id"
                size="xs"
                class="h-auto min-h-9 whitespace-normal wrap-anywhere"
                :variant="modelValue.density === opt.id ? 'default' : 'outline'"
                @click="patch({ density: opt.id })"
              >
                {{ opt.label }}
              </Button>
            </div>
          </div>
        </SettingsSection>
        <SettingsSection value="types" :title="t('interactions.danmakuTypes')">
          <!-- Mode Filters -->
          <div class="space-y-1.5">
            <div class="grid grid-cols-3 gap-1">
              <Button
                size="xs"
                class="h-auto min-h-9 whitespace-normal wrap-anywhere"
                :aria-pressed="modelValue.showScroll"
                :variant="modelValue.showScroll ? 'secondary' : 'outline'"
                @click="patch({ showScroll: !modelValue.showScroll })"
              >
                {{ t('interactions.danmakuModeScroll') }}
              </Button>
              <Button
                size="xs"
                class="h-auto min-h-9 whitespace-normal wrap-anywhere"
                :aria-pressed="modelValue.showTop"
                :variant="modelValue.showTop ? 'secondary' : 'outline'"
                @click="patch({ showTop: !modelValue.showTop })"
              >
                {{ t('interactions.danmakuModeTop') }}
              </Button>
              <Button
                size="xs"
                class="h-auto min-h-9 whitespace-normal wrap-anywhere"
                :aria-pressed="modelValue.showBottom"
                :variant="modelValue.showBottom ? 'secondary' : 'outline'"
                @click="patch({ showBottom: !modelValue.showBottom })"
              >
                {{ t('interactions.danmakuModeBottom') }}
              </Button>
            </div>
          </div>
        </SettingsSection>
      </AccordionRoot>
    </PopoverContent>
  </Popover>
</template>
