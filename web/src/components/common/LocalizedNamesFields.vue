<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import OptionalFields from '@/components/ui/OptionalFields.vue'
import { SUPPORTED_LOCALE_OPTIONS } from '@/utils/localizedName'

const props = withDefaults(
  defineProps<{
    modelValue: Record<string, string>
    disabled?: boolean
    idPrefix?: string
  }>(),
  {
    disabled: false,
    idPrefix: 'localized-name',
  },
)

const emit = defineEmits<{
  'update:modelValue': [value: Record<string, string>]
}>()

const { t } = useI18n()

const knownCodes = new Set<string>(SUPPORTED_LOCALE_OPTIONS.map((opt) => opt.code))

const extraLocaleCodes = computed(() =>
  Object.keys(props.modelValue)
    .filter((code) => !knownCodes.has(code))
    .sort(),
)

function updateLocaleValue(code: string, value: string): void {
  emit('update:modelValue', {
    ...props.modelValue,
    [code]: value,
  })
}
</script>

<template>
  <OptionalFields :label="t('repository.localizedNamesLabel')" :summary="Object.keys(modelValue).filter(code => modelValue[code]?.trim()).join(' · ')">
    <div>
      <p class="text-[11px] leading-snug text-muted-foreground">
        {{ t('repository.localizedNamesHint') }}
      </p>
    </div>

    <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
      <div v-for="opt in SUPPORTED_LOCALE_OPTIONS" :key="opt.code">
        <label
          :for="`${idPrefix}-${opt.code}`"
          class="mb-1 flex items-center justify-between text-[11px] font-medium text-muted-foreground"
        >
          <span>{{ opt.nativeLabel }}</span>
          <span class="font-mono text-[10px] opacity-75">{{ opt.code }}</span>
        </label>
        <input
          :id="`${idPrefix}-${opt.code}`"
          :value="modelValue[opt.code] ?? ''"
          type="text"
          maxlength="128"
          :disabled="disabled"
          :placeholder="t('repository.localizedNamePlaceholder', { lang: opt.nativeLabel })"
          class="flex h-8.5 w-full rounded-md border border-input bg-background px-2.5 py-1 text-sm shadow-2xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50"
          @input="updateLocaleValue(opt.code, ($event.target as HTMLInputElement).value)"
        />
      </div>

      <div v-for="code in extraLocaleCodes" :key="code">
        <label
          :for="`${idPrefix}-${code}`"
          class="mb-1 flex items-center justify-between text-[11px] font-medium text-muted-foreground"
        >
          <span class="font-mono">{{ code }}</span>
        </label>
        <input
          :id="`${idPrefix}-${code}`"
          :value="modelValue[code] ?? ''"
          type="text"
          maxlength="128"
          :disabled="disabled"
          class="flex h-8.5 w-full rounded-md border border-input bg-background px-2.5 py-1 text-sm shadow-2xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50"
          @input="updateLocaleValue(code, ($event.target as HTMLInputElement).value)"
        />
      </div>
    </div>
  </OptionalFields>
</template>
