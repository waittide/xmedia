<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuRotateCw } from 'vue-icons-plus/lu'
import FontPickerField from '@/components/FontPickerField.vue'
import {
  AppColorPicker,
  Button,
  Card,
  SimpleSelect,
  Switch,
  type SelectOption,
} from '@/components/ui'
import { useThemeStore } from '@/stores/theme'
import { APP_ICON_PRESETS } from '@/theme/appIcons'
import { SEED_PRESETS, type ThemeMode } from '@/theme/shadcn'
import type { LocaleCode } from '@/types/api'

const { t } = useI18n()
const themeStore = useThemeStore()
const colorPickerWrapRef = ref<HTMLElement | null>(null)

const themeModeOptions = computed<SelectOption<ThemeMode>[]>(() => [
  { value: 'system', label: t('theme.system') },
  { value: 'light', label: t('theme.light') },
  { value: 'dark', label: t('theme.dark') },
])

const localeOptions: SelectOption<LocaleCode>[] = [
  { value: 'zh-CN', label: '简体中文' },
  { value: 'en-US', label: 'English' },
]

const isCustomSeed = computed(
  () => !SEED_PRESETS.some((preset) => preset.hex === themeStore.effectiveSeedColor),
)

const selectedSeedOption = computed(() =>
  isCustomSeed.value ? 'custom' : themeStore.effectiveSeedColor,
)

const seedColorOptions = computed<SelectOption[]>(() => [
  ...SEED_PRESETS.map((preset) => ({
    value: preset.hex,
    label: t(`theme.seeds.${preset.id}`),
  })),
  {
    value: 'custom',
    label: isCustomSeed.value
      ? `${t('theme.customSeedLabel')} (${themeStore.effectiveSeedColor.toUpperCase()})`
      : `${t('theme.customSeedLabel')}…`,
  },
])

const appIconOptions = computed<SelectOption[]>(() =>
  APP_ICON_PRESETS.map((preset) => ({
    value: preset.id,
    label: t(`theme.icons.${preset.id}`),
  })),
)

function onThemeModeChange(val: string): void {
  if (val === 'system' || val === 'light' || val === 'dark') {
    themeStore.setThemeMode(val)
  }
}

function onLocaleChange(val: string): void {
  if (val === 'zh-CN' || val === 'en-US') {
    themeStore.setLocale(val)
  }
}

function onSeedOptionChange(val: string): void {
  if (val === 'custom') {
    void nextTick(() => {
      colorPickerWrapRef.value?.querySelector('button')?.click()
    })
    return
  }
  themeStore.setSeedColor(val)
}

function onAppIconChange(val: string): void {
  const matched = APP_ICON_PRESETS.find((preset) => preset.id === val)
  if (matched) {
    themeStore.setAppIcon(matched.id)
  }
}
</script>

<template>
  <section class="flex flex-col gap-3">
    <h3 class="text-xs font-medium tracking-wider text-muted-foreground uppercase">
      {{ t('theme.title') }}
    </h3>

    <Card class="divide-y divide-border overflow-hidden">
      <!-- 1. Theme Mode -->
      <div class="flex min-h-12 items-center justify-between gap-3 px-4 py-2.5 sm:px-5">
        <span class="min-w-0 flex-1 wrap-anywhere text-sm font-medium text-foreground">
          {{ t('theme.modeTitle') }}
        </span>
        <div class="w-40 max-w-[58%] shrink-0 sm:w-48">
          <SimpleSelect
            size="sm"
            :model-value="themeStore.themeMode"
            :options="themeModeOptions"
            :aria-label="t('theme.modeTitle')"
            @update:model-value="onThemeModeChange"
          />
        </div>
      </div>

      <!-- 2. Language -->
      <div class="flex min-h-12 items-center justify-between gap-3 px-4 py-2.5 sm:px-5">
        <span class="min-w-0 flex-1 wrap-anywhere text-sm font-medium text-foreground">
          {{ t('theme.languageTitle') }}
        </span>
        <div class="w-40 max-w-[58%] shrink-0 sm:w-48">
          <SimpleSelect
            size="sm"
            :model-value="themeStore.locale"
            :options="localeOptions"
            :aria-label="t('theme.languageTitle')"
            @update:model-value="onLocaleChange"
          />
        </div>
      </div>

      <!-- 3. Accent Color -->
      <div class="flex min-h-12 items-center justify-between gap-3 px-4 py-2.5 sm:px-5">
        <div class="flex min-w-0 flex-1 items-center gap-2">
          <span class="wrap-anywhere text-sm font-medium text-foreground">
            {{ t('theme.seedColorTitle') }}
          </span>
          <Button
            v-if="themeStore.seedColor !== null"
            variant="ghost"
            size="xs"
            class="h-6 px-1.5 text-muted-foreground"
            :title="t('theme.resetDefaults')"
            :aria-label="t('theme.resetDefaults')"
            @click="themeStore.resetSeedColor()"
          >
            <LuRotateCw class="size-3" />
            <span>{{ t('theme.resetDefaults') }}</span>
          </Button>
        </div>

        <div class="flex w-40 max-w-[58%] shrink-0 items-center gap-2 sm:w-48">
          <div ref="colorPickerWrapRef" class="shrink-0">
            <AppColorPicker
              :model-value="themeStore.effectiveSeedColor"
              compact
              @update:model-value="themeStore.setSeedColor($event)"
            />
          </div>
          <div class="min-w-0 flex-1">
            <SimpleSelect
              size="sm"
              :model-value="selectedSeedOption"
              :options="seedColorOptions"
              :aria-label="t('theme.seedColorTitle')"
              @update:model-value="onSeedOptionChange"
            />
          </div>
        </div>
      </div>

      <!-- 4. App Icon -->
      <div class="flex min-h-12 items-center justify-between gap-3 px-4 py-2.5 sm:px-5">
        <div class="flex min-w-0 flex-1 items-center gap-2">
          <img
            :src="themeStore.appIconSrc"
            alt=""
            aria-hidden="true"
            class="size-6 shrink-0 rounded-md select-none"
          />
          <span class="wrap-anywhere text-sm font-medium text-foreground">
            {{ t('theme.appIconTitle') }}
          </span>
        </div>
        <div class="w-40 max-w-[58%] shrink-0 sm:w-48">
          <SimpleSelect
            size="sm"
            :model-value="themeStore.effectiveAppIcon"
            :options="appIconOptions"
            :aria-label="t('theme.appIconTitle')"
            @update:model-value="onAppIconChange"
          />
        </div>
      </div>

      <!-- 5. UI Font -->
      <div data-appearance-ui-font class="px-4 py-2.5 sm:px-5">
        <FontPickerField
          :model-value="themeStore.uiFont"
          compact
          @update:model-value="themeStore.setUiFont($event)"
        >
          <template #label>
            <div class="flex items-center gap-2">
              <span class="wrap-anywhere text-sm font-medium text-foreground">
                {{ t('theme.uiFontTitle') }}
              </span>
              <Button
                v-if="themeStore.uiFont !== null"
                variant="ghost"
                size="xs"
                class="h-6 px-1.5 text-muted-foreground"
                :title="t('theme.resetDefaults')"
                :aria-label="t('theme.resetDefaults')"
                @click="themeStore.resetUiFont()"
              >
                <LuRotateCw class="size-3" />
                <span>{{ t('theme.resetDefaults') }}</span>
              </Button>
            </div>
          </template>
        </FontPickerField>
      </div>

      <!-- 6. Navigation Labels -->
      <div class="flex min-h-12 items-center justify-between gap-3 px-4 py-2.5 sm:px-5">
        <div class="min-w-0 flex-1">
          <span class="block wrap-anywhere text-sm font-medium text-foreground">
            {{ t('theme.showSidebarLabels') }}
          </span>
        </div>
        <Switch
          :model-value="themeStore.showSidebarLabels"
          :aria-label="t('theme.showSidebarLabels')"
          @update:model-value="themeStore.setShowSidebarLabels($event)"
        />
      </div>

      <div class="flex min-h-12 items-center justify-between gap-3 px-4 py-2.5 sm:px-5">
        <div class="min-w-0 flex-1">
          <span class="block wrap-anywhere text-sm font-medium text-foreground">
            {{ t('theme.showNavLabels') }}
          </span>
        </div>
        <Switch
          :model-value="themeStore.showNavLabels"
          :aria-label="t('theme.showNavLabels')"
          @update:model-value="themeStore.setShowNavLabels($event)"
        />
      </div>
    </Card>
  </section>
</template>
