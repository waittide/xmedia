<script setup lang="ts">
import { computed, onMounted, ref, useSlots } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuCheck, LuUpload, LuX } from 'vue-icons-plus/lu'
import { Button, SimpleSelect, type SelectOption } from '@/components/ui'
import { useSnackbarStore } from '@/stores/snackbar'
import {
  canManageCustomFonts,
  deleteCustomFont,
  ensureCustomFontsLoaded,
  ensureLocalSystemFontsLoaded,
  localSystemFonts,
  resolveFontStack,
  sanitizeFontFamilyName,
  uploadedFonts,
  uploadCustomFontFiles,
  uploadingFonts,
} from '@/theme/customFonts'
import type { CustomFontDto } from '@/types/api'

const props = withDefaults(
  defineProps<{
    modelValue: string | null
    allowInherit?: boolean
    compact?: boolean
    ariaLabel?: string
  }>(),
  {
    allowInherit: false,
    compact: false,
    ariaLabel: undefined,
  },
)

const emit = defineEmits<{
  'update:modelValue': [value: string]
}>()

const slots = useSlots()
const { t } = useI18n()
const snackbarStore = useSnackbarStore()

const hasLabelSlot = computed(() => Boolean(slots.label))
const fileInputRef = ref<HTMLInputElement | null>(null)
const deletingFontId = ref<string | null>(null)

const effectiveValue = computed<string>(() => {
  const raw = props.modelValue?.trim() ?? ''
  if (!raw) return 'system-ui'
  return raw
})

const selectOptions = computed<SelectOption[]>(() => {
  const opts: SelectOption[] = []

  if (props.allowInherit) {
    opts.push({
      value: 'inherit',
      label: t('theme.fonts.presetInherit'),
    })
  }

  opts.push(
    { value: 'system-ui', label: t('theme.fonts.presetSystem'), previewFont: resolveFontStack('system-ui') },
    { value: 'sans', label: t('theme.fonts.presetSans'), previewFont: resolveFontStack('sans') },
    { value: 'serif', label: t('theme.fonts.presetSerif'), previewFont: resolveFontStack('serif') },
    { value: 'mono', label: t('theme.fonts.presetMono'), previewFont: resolveFontStack('mono') },
  )

  for (const font of uploadedFonts.value) {
    const val = `font:${font.id}`
    opts.push({
      value: val,
      label: font.name,
      badge: font.format.toUpperCase(),
      previewFont: resolveFontStack(val),
    })
  }

  const current = effectiveValue.value
  const isBuiltin =
    current === 'inherit' ||
    current === 'system-ui' ||
    current === 'sans' ||
    current === 'serif' ||
    current === 'mono'

  if (!isBuiltin) {
    if (current.startsWith('font:')) {
      const existsInUploaded = uploadedFonts.value.some((f) => `font:${f.id}` === current)
      if (!existsInUploaded) {
        opts.push({
          value: current,
          label: t('theme.fonts.customBadge'),
        })
      }
    } else if (!localSystemFonts.value.includes(current)) {
      opts.push({
        value: current,
        label: current,
        badge: t('theme.fonts.localBadge'),
        previewFont: resolveFontStack(current),
      })
    }
  }

  for (const fam of localSystemFonts.value) {
    opts.push({
      value: fam,
      label: fam,
      badge: t('theme.fonts.localBadge'),
      previewFont: resolveFontStack(fam),
    })
  }

  return opts
})

function handleSelectChange(next: string): void {
  emit('update:modelValue', next)
}

function triggerFileUpload(): void {
  if (uploadingFonts.value) return
  fileInputRef.value?.click()
}

async function onFileInputChange(ev: Event): Promise<void> {
  const input = ev.target
  if (!(input instanceof HTMLInputElement)) return
  const files = input.files ? Array.from(input.files) : []
  input.value = ''
  if (files.length === 0) return

  try {
    const created = await uploadCustomFontFiles(files)
    const first = created[0]
    if (first) {
      emit('update:modelValue', `font:${first.id}`)
      snackbarStore.show(t('theme.fonts.uploadedToast', { name: first.name }))
    }
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err)
    snackbarStore.show({ message, tone: 'error' })
  }
}

function formatCustomOptionLabel(rawQuery: string): string | null {
  const cleaned = sanitizeFontFamilyName(rawQuery)
  if (!cleaned) return null
  return t('theme.fonts.useCustomFontOption', { name: cleaned })
}

function handleDropdownOpen(): void {
  void ensureLocalSystemFontsLoaded({ fromUserGesture: true })
}

async function handleDeleteFont(font: CustomFontDto): Promise<void> {
  if (deletingFontId.value) return
  deletingFontId.value = font.id
  try {
    await deleteCustomFont(font.id)
    snackbarStore.show(t('theme.fonts.deletedToast', { name: font.name }))
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err)
    snackbarStore.show({ message, tone: 'error' })
  } finally {
    deletingFontId.value = null
  }
}

onMounted(() => {
  void ensureCustomFontsLoaded()
  void ensureLocalSystemFontsLoaded()
})
</script>

<template>
  <div data-font-picker class="flex flex-col" :class="compact ? 'gap-2.5' : 'gap-3'">
    <!-- Inline Preference Row Layout (Left Label Slot + Right Upload Icon & Select) -->
    <div v-if="hasLabelSlot" class="flex min-h-[32px] items-center justify-between gap-3">
      <div class="min-w-0 flex-1">
        <slot name="label" />
      </div>

      <div class="flex w-40 max-w-[58%] shrink-0 items-center gap-2 sm:w-48">
        <Button
          v-if="canManageCustomFonts"
          variant="outline"
          size="icon-sm"
          :disabled="uploadingFonts"
          :title="t('theme.fonts.uploadBtn')"
          :aria-label="t('theme.fonts.uploadBtn')"
          data-font-upload-btn
          @click="triggerFileUpload"
        >
          <LuUpload class="size-3.5" aria-hidden="true" />
        </Button>

        <div class="min-w-0 flex-1">
          <SimpleSelect
            :model-value="effectiveValue"
            :options="selectOptions"
            size="sm"
            searchable
            :search-placeholder="t('theme.fonts.searchPlaceholder')"
            :custom-option-label="formatCustomOptionLabel"
            :normalize-custom-value="sanitizeFontFamilyName"
            :aria-label="ariaLabel || t('theme.uiFontTitle')"
            @open="handleDropdownOpen"
            @update:model-value="handleSelectChange"
          />
        </div>
      </div>
    </div>

    <div v-else class="flex items-center gap-2">
      <div class="min-w-0 flex-1">
        <SimpleSelect
          :model-value="effectiveValue"
          :options="selectOptions"
          :size="compact ? 'sm' : 'default'"
          searchable
          :search-placeholder="t('theme.fonts.searchPlaceholder')"
          :custom-option-label="formatCustomOptionLabel"
          :normalize-custom-value="sanitizeFontFamilyName"
          :aria-label="ariaLabel || t('theme.uiFontTitle')"
          @open="handleDropdownOpen"
          @update:model-value="handleSelectChange"
        />
      </div>

      <Button
        v-if="canManageCustomFonts"
        variant="secondary"
        :size="compact ? 'sm' : 'default'"
        :loading="uploadingFonts"
        class="shrink-0"
        data-font-upload-btn
        @click="triggerFileUpload"
      >
        <LuUpload class="size-3.5" aria-hidden="true" />
        <span>{{ t('theme.fonts.uploadBtn') }}</span>
      </Button>
    </div>

    <input
      v-if="canManageCustomFonts"
      ref="fileInputRef"
      type="file"
      multiple
      accept=".ttf,.otf,.ttc,.woff,.woff2"
      class="hidden"
      data-font-file-input
      @change="onFileInputChange"
    />

    <!-- Uploaded Font Chips (Selectable + Deletable) -->
    <div
      v-if="uploadedFonts.length > 0"
      class="flex flex-wrap items-center gap-1.5"
      role="group"
      :aria-label="t('theme.fonts.uploadedLabel')"
    >
      <span
        v-for="font in uploadedFonts"
        :key="font.id"
        :data-uploaded-font-id="font.id"
        class="inline-flex h-7 max-w-full items-center rounded-md border transition-colors select-none"
        :class="
          effectiveValue === `font:${font.id}`
            ? 'border-primary/40 bg-secondary text-secondary-foreground'
            : 'border-border bg-background text-foreground hover:bg-accent'
        "
      >
        <button
          type="button"
          :aria-pressed="effectiveValue === `font:${font.id}`"
          class="inline-flex h-full min-w-0 cursor-pointer items-center gap-1.5 pl-2 text-xs font-medium"
          :class="canManageCustomFonts ? 'pr-1' : 'pr-2'"
          @click="handleSelectChange(`font:${font.id}`)"
        >
          <LuCheck
            v-if="effectiveValue === `font:${font.id}`"
            class="size-3 shrink-0"
            aria-hidden="true"
          />
          <span class="max-w-40 truncate">{{ font.name }}</span>
          <span class="shrink-0 rounded bg-muted px-1 py-0.2 text-[10px] text-muted-foreground">
            {{ font.format.toUpperCase() }}
          </span>
        </button>

        <button
          v-if="canManageCustomFonts"
          type="button"
          :disabled="deletingFontId === font.id"
          :data-delete-font-id="font.id"
          :aria-label="t('theme.fonts.deleteAria', { name: font.name })"
          class="mr-0.5 inline-flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-sm text-muted-foreground hover:bg-destructive/10 hover:text-destructive disabled:pointer-events-none disabled:opacity-50"
          @click.stop="handleDeleteFont(font)"
        >
          <LuX class="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      </span>
    </div>
  </div>
</template>
