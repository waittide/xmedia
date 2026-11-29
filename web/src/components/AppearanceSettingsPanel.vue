<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuRotateCw } from 'vue-icons-plus/lu'
import FontPickerField from '@/components/FontPickerField.vue'
import AppColorPicker from '@/components/ui/AppColorPicker.vue'
import MdSelect, { type SelectOption } from '@/components/ui/MdSelect.vue'
import MdSwitch from '@/components/ui/MdSwitch.vue'
import { useThemeStore } from '@/stores/theme'
import { APP_ICON_PRESETS } from '@/theme/appIcons'
import { SEED_PRESETS, type ThemeMode } from '@/theme/md3'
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
  <!-- Theme, Language, Seed Color, App Icon & UI Font (Left Description + Right Select) -->
  <section class="space-y-2">
    <h2 class="text-label-large px-1 text-primary">
      {{ t('theme.title') }}
    </h2>

    <div class="divide-y divide-outline-variant/25 overflow-hidden rounded-corner-xl bg-surface-container-low">
      <!-- 1. Theme Mode -->
      <div class="flex min-h-[56px] items-center justify-between gap-4 px-4 py-3 sm:px-5">
        <div class="min-w-0 flex-1">
          <span class="text-body-large text-on-surface">
            {{ t('theme.modeTitle') }}
          </span>
        </div>
        <div class="w-40 shrink-0 sm:w-48">
          <MdSelect
            size="sm"
            :model-value="themeStore.themeMode"
            :options="themeModeOptions"
            :aria-label="t('theme.modeTitle')"
            @update:model-value="onThemeModeChange"
          />
        </div>
      </div>

      <!-- 2. Language -->
      <div class="flex min-h-[56px] items-center justify-between gap-4 px-4 py-3 sm:px-5">
        <div class="min-w-0 flex-1">
          <span class="text-body-large text-on-surface">
            {{ t('theme.languageTitle') }}
          </span>
        </div>
        <div class="w-40 shrink-0 sm:w-48">
          <MdSelect
            size="sm"
            :model-value="themeStore.locale"
            :options="localeOptions"
            :aria-label="t('theme.languageTitle')"
            @update:model-value="onLocaleChange"
          />
        </div>
      </div>

      <!-- 3. Seed Color -->
      <div class="flex min-h-[56px] items-center justify-between gap-4 px-4 py-3 sm:px-5">
        <div class="min-w-0 flex-1">
          <div class="flex flex-wrap items-center gap-2">
            <span class="text-body-large text-on-surface">
              {{ t('theme.seedColorTitle') }}
            </span>
            <button
              v-if="themeStore.seedColor !== null"
              type="button"
              :title="t('theme.resetDefaults')"
              :aria-label="t('theme.resetDefaults')"
              class="md-state text-label-small inline-flex cursor-pointer items-center gap-1 rounded-corner-xs px-1.5 py-0.5 text-primary hover:bg-primary/10"
              @click="themeStore.resetSeedColor()"
            >
              <LuRotateCw class="h-3 w-3" aria-hidden="true" />
              <span>{{ t('theme.resetDefaults') }}</span>
            </button>
          </div>
        </div>
        <div class="flex w-40 shrink-0 items-center gap-2 sm:w-48">
          <span ref="colorPickerWrapRef" class="inline-flex shrink-0">
            <AppColorPicker
              :model-value="themeStore.effectiveSeedColor"
              @update:model-value="themeStore.setSeedColor($event)"
            />
          </span>
          <div class="min-w-0 flex-1">
            <MdSelect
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
      <div class="flex min-h-[56px] items-center justify-between gap-4 px-4 py-3 sm:px-5">
        <div class="min-w-0 flex-1">
          <div class="flex flex-wrap items-center gap-2">
            <span class="text-body-large text-on-surface">
              {{ t('theme.appIconTitle') }}
            </span>
            <button
              v-if="themeStore.appIcon !== null"
              type="button"
              :title="t('theme.resetDefaults')"
              :aria-label="t('theme.resetDefaults')"
              class="md-state text-label-small inline-flex cursor-pointer items-center gap-1 rounded-corner-xs px-1.5 py-0.5 text-primary hover:bg-primary/10"
              @click="themeStore.resetAppIcon()"
            >
              <LuRotateCw class="h-3 w-3" aria-hidden="true" />
              <span>{{ t('theme.resetDefaults') }}</span>
            </button>
          </div>
          <p class="text-body-small mt-0.5 text-on-surface-variant">
            {{ t('theme.appIconHint') }}
          </p>
        </div>
        <div class="flex w-40 shrink-0 items-center gap-2 sm:w-48">
          <img
            :src="themeStore.appIconSrc"
            alt=""
            aria-hidden="true"
            class="h-8 w-8 shrink-0 select-none"
          />
          <div class="min-w-0 flex-1">
            <MdSelect
              size="sm"
              :model-value="themeStore.effectiveAppIcon"
              :options="appIconOptions"
              :aria-label="t('theme.appIconTitle')"
              @update:model-value="onAppIconChange"
            />
          </div>
        </div>
      </div>

      <!-- 5. UI Font -->
      <div data-appearance-ui-font class="px-4 py-3 sm:px-5">
        <FontPickerField
          compact
          :model-value="themeStore.uiFont ?? 'system-ui'"
          :aria-label="t('theme.uiFontTitle')"
          @update:model-value="themeStore.setUiFont($event === 'system-ui' ? null : $event)"
        >
          <template #label>
            <div class="flex flex-wrap items-center gap-2">
              <span class="text-body-large text-on-surface">
                {{ t('theme.uiFontTitle') }}
              </span>
              <button
                v-if="themeStore.uiFont !== null"
                type="button"
                data-reset-ui-font
                :title="t('theme.resetDefaults')"
                :aria-label="t('theme.resetDefaults')"
                class="md-state text-label-small inline-flex cursor-pointer items-center gap-1 rounded-corner-xs px-1.5 py-0.5 text-primary hover:bg-primary/10"
                @click="themeStore.resetUiFont()"
              >
                <LuRotateCw class="h-3 w-3" aria-hidden="true" />
                <span>{{ t('theme.resetDefaults') }}</span>
              </button>
            </div>
            <p class="text-body-small mt-0.5 text-on-surface-variant">
              {{ t('theme.uiFontHint') }}
            </p>
          </template>
        </FontPickerField>
      </div>
    </div>
  </section>

  <!-- Sidebar & Navigation Bar Labels (Left Description + Right Switch) -->
  <section data-appearance-nav-labels class="space-y-2">
    <div class="px-1">
      <h2 class="text-label-large text-primary">
        {{ t('theme.navDisplayTitle') }}
      </h2>
      <p class="text-body-small mt-0.5 text-on-surface-variant">
        {{ t('theme.navDisplayHint') }}
      </p>
    </div>

    <div class="divide-y divide-outline-variant/25 overflow-hidden rounded-corner-xl bg-surface-container-low">
      <div
        class="flex min-h-[56px] cursor-pointer items-center justify-between gap-4 px-4 py-3 transition-colors duration-150 ease-standard hover:bg-surface-container sm:px-5"
        @click="themeStore.setShowSidebarLabels(!themeStore.showSidebarLabels)"
      >
        <span class="text-body-large min-w-0 flex-1 text-on-surface select-none">
          {{ t('theme.showSidebarLabels') }}
        </span>
        <span class="shrink-0" @click.stop>
          <MdSwitch
            :model-value="themeStore.showSidebarLabels"
            :aria-label="t('theme.showSidebarLabels')"
            @update:model-value="themeStore.setShowSidebarLabels($event)"
          />
        </span>
      </div>

      <div
        class="flex min-h-[56px] cursor-pointer items-center justify-between gap-4 px-4 py-3 transition-colors duration-150 ease-standard hover:bg-surface-container sm:px-5"
        @click="themeStore.setShowNavLabels(!themeStore.showNavLabels)"
      >
        <span class="text-body-large min-w-0 flex-1 text-on-surface select-none">
          {{ t('theme.showNavLabels') }}
        </span>
        <span class="shrink-0" @click.stop>
          <MdSwitch
            :model-value="themeStore.showNavLabels"
            :aria-label="t('theme.showNavLabels')"
            @update:model-value="themeStore.setShowNavLabels($event)"
          />
        </span>
      </div>
    </div>
  </section>
</template>
