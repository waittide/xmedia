<script setup lang="ts">
import { computed, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuCheck, LuMonitor, LuMoon, LuPalette, LuRotateCw, LuSun } from 'vue-icons-plus/lu'
import {
  Button,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Separator,
} from '@/components/ui'
import { useThemeStore } from '@/stores/theme'
import { chooseContrastText, SEED_PRESETS, type ThemeMode } from '@/theme/shadcn'
import type { LocaleCode } from '@/types/api'

withDefaults(
  defineProps<{
    showLanguage?: boolean
  }>(),
  {
    showLanguage: false,
  },
)

const { t } = useI18n()
const themeStore = useThemeStore()

const modeOptions = computed<Array<{ value: ThemeMode; label: string; icon: Component }>>(() => [
  { value: 'system', label: t('theme.system'), icon: LuMonitor },
  { value: 'light', label: t('theme.light'), icon: LuSun },
  { value: 'dark', label: t('theme.dark'), icon: LuMoon },
])

const localeOptions: Array<{ value: LocaleCode; label: string }> = [
  { value: 'zh-CN', label: '简体中文' },
  { value: 'en-US', label: 'English' },
]
</script>

<template>
  <Popover>
    <PopoverTrigger as-child>
      <Button
        variant="ghost"
        size="icon-sm"
        :aria-label="t('theme.title')"
        :title="t('theme.title')"
      >
        <LuPalette class="size-4" aria-hidden="true" />
      </Button>
    </PopoverTrigger>

    <PopoverContent align="end" class="w-72 p-3.5">
      <div class="flex flex-col gap-3">
        <!-- Theme Mode -->
        <div class="flex flex-col gap-1.5">
          <span class="text-xs font-medium text-muted-foreground">{{ t('theme.modeTitle') }}</span>
          <div
            role="radiogroup"
            :aria-label="t('theme.modeTitle')"
            class="grid grid-cols-3 gap-1 rounded-md bg-muted p-0.5"
          >
            <button
              v-for="opt in modeOptions"
              :key="opt.value"
              type="button"
              role="radio"
              :aria-checked="themeStore.themeMode === opt.value"
              class="flex cursor-pointer items-center justify-center gap-1 rounded-sm px-2 py-1.5 text-xs font-medium transition-colors"
              :class="
                themeStore.themeMode === opt.value
                  ? 'bg-background text-foreground shadow-2xs'
                  : 'text-muted-foreground hover:text-foreground'
              "
              @click="themeStore.setThemeMode(opt.value)"
            >
              <component :is="opt.icon" class="size-3.5 shrink-0" aria-hidden="true" />
              <span class="truncate">{{ opt.label }}</span>
            </button>
          </div>
        </div>

        <!-- Accent Color -->
        <div class="flex flex-col gap-1.5">
          <div class="flex items-center justify-between">
            <span class="text-xs font-medium text-muted-foreground">{{ t('theme.seedColorTitle') }}</span>
            <button
              v-if="themeStore.seedColor !== null"
              type="button"
              class="inline-flex cursor-pointer items-center gap-1 text-[11px] font-medium text-muted-foreground hover:text-foreground"
              @click="themeStore.resetSeedColor()"
            >
              <LuRotateCw class="size-3" />
              <span>{{ t('theme.resetDefaults') }}</span>
            </button>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <button
              v-for="preset in SEED_PRESETS"
              :key="preset.id"
              type="button"
              :title="t(`theme.seeds.${preset.id}`)"
              :aria-label="t(`theme.seeds.${preset.id}`)"
              class="flex size-6 cursor-pointer items-center justify-center rounded-full border border-border transition-transform hover:scale-110 focus-visible:ring-2 focus-visible:ring-ring"
              :style="{ backgroundColor: preset.hex, color: chooseContrastText(preset.hex) }"
              @click="themeStore.setSeedColor(preset.hex)"
            >
              <LuCheck
                v-if="themeStore.effectiveSeedColor === preset.hex"
                class="size-3.5"
                aria-hidden="true"
              />
            </button>
          </div>
        </div>

        <!-- Language -->
        <template v-if="showLanguage">
          <Separator />
          <div class="flex flex-col gap-1.5">
            <span class="text-xs font-medium text-muted-foreground">{{ t('theme.languageTitle') }}</span>
            <div class="grid grid-cols-2 gap-1 rounded-md bg-muted p-0.5">
              <button
                v-for="opt in localeOptions"
                :key="opt.value"
                type="button"
                class="cursor-pointer rounded-sm px-2 py-1.5 text-xs font-medium transition-colors"
                :class="
                  themeStore.locale === opt.value
                    ? 'bg-background text-foreground shadow-2xs'
                    : 'text-muted-foreground hover:text-foreground'
                "
                @click="themeStore.setLocale(opt.value)"
              >
                {{ opt.label }}
              </button>
            </div>
          </div>
        </template>
      </div>
    </PopoverContent>
  </Popover>
</template>
