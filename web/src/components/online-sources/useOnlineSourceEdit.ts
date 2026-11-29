import { computed, ref, watch, type Ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useSnackbarStore } from '@/stores/snackbar'
import { normalizeSourceGroupInput } from './sourceGroups'
import {
  extractApiError,
  type OnlineSourceManagerAdapter,
  type OnlineSourceSummaryDto,
} from './types'

export function numVal(val: unknown, fallback = 0): number {
  if (typeof val === 'number' && Number.isFinite(val)) return Math.trunc(val)
  if (typeof val === 'string' && val.trim()) {
    const n = Number(val.trim())
    if (Number.isFinite(n)) return Math.trunc(n)
  }
  return fallback
}

export interface UseOnlineSourceEditOptions<S extends OnlineSourceSummaryDto> {
  open: Ref<boolean>
  source: Ref<S | null>
  adapter: OnlineSourceManagerAdapter<S>
  onSaved: (source: S) => void
  onSavedAndDebug: (source: S) => void
  onClose: () => void
}

export function useOnlineSourceEdit<S extends OnlineSourceSummaryDto>(
  options: UseOnlineSourceEditOptions<S>,
) {
  const { t } = useI18n()
  const snackbar = useSnackbarStore()

  const loading = ref(false)
  const saving = ref(false)
  const loadError = ref<string | null>(null)
  const codeText = ref('')
  const groupName = ref('')
  const weight = ref('0')
  const enabled = ref(true)

  let loadSeq = 0
  let saveSeq = 0

  const codeValidation = computed<{ valid: boolean; error: string | null }>(() => {
    const code = codeText.value.trim()
    if (!code) {
      return { valid: false, error: t('onlineSources.edit.jsEmptyError') }
    }
    if (!code.includes('definePlugin')) {
      return { valid: false, error: t('onlineSources.edit.jsDefinePluginError') }
    }
    return { valid: true, error: null }
  })

  function resetState(): void {
    loadSeq += 1
    saveSeq += 1
    loading.value = false
    saving.value = false
    loadError.value = null
    codeText.value = ''
    groupName.value = ''
    weight.value = '0'
    enabled.value = true
  }

  async function loadSourceDetail(): Promise<void> {
    const src = options.source.value
    if (!src) return
    const targetId = src.id
    const seq = ++loadSeq
    loading.value = true
    loadError.value = null
    groupName.value = src.group_name ?? ''
    weight.value = String(src.weight ?? 0)
    enabled.value = src.enabled

    try {
      const raw = await options.adapter.fetchSourceRaw(targetId)
      if (seq !== loadSeq || !options.open.value || options.source.value?.id !== targetId) return
      codeText.value = raw
    } catch (err) {
      if (seq !== loadSeq || !options.open.value || options.source.value?.id !== targetId) return
      loadError.value = extractApiError(err)
    } finally {
      if (seq === loadSeq) {
        loading.value = false
      }
    }
  }

  watch(
    [() => options.open.value, () => options.source.value?.id],
    ([isOpen, srcId], prev) => {
      const [prevOpen, prevId] = prev ?? [false, undefined]
      if (isOpen === prevOpen && srcId === prevId) return
      if (!isOpen || !srcId) {
        resetState()
        return
      }
      void loadSourceDetail()
    },
    { immediate: true },
  )

  async function copyCode(): Promise<void> {
    try {
      await navigator.clipboard.writeText(codeText.value)
      snackbar.show({ message: t('onlineSources.edit.jsCopied') })
    } catch {
      snackbar.show({ message: t('onlineSources.edit.copyFailed'), tone: 'error' })
    }
  }

  async function saveSource(openDebugAfter = false): Promise<void> {
    const src = options.source.value
    if (!src || saving.value) return
    if (!codeValidation.value.valid) {
      snackbar.show({
        message: codeValidation.value.error || t('onlineSources.edit.jsEmptyError'),
        tone: 'error',
      })
      return
    }

    const targetId = src.id
    const seq = ++saveSeq
    saving.value = true
    try {
      const updated = await options.adapter.updateSource(targetId, {
        group_name: normalizeSourceGroupInput(groupName.value),
        enabled: enabled.value,
        weight: numVal(weight.value, 0),
        content: codeText.value,
      })
      if (seq !== saveSeq || !options.open.value || options.source.value?.id !== targetId) return
      snackbar.show({
        message: t('onlineSources.edit.savedMsg', { name: updated.name }),
      })
      if (openDebugAfter) {
        options.onSavedAndDebug(updated)
      } else {
        options.onSaved(updated)
        options.onClose()
      }
    } catch (err) {
      if (seq !== saveSeq || !options.open.value || options.source.value?.id !== targetId) return
      snackbar.show({ message: extractApiError(err), tone: 'error' })
    } finally {
      if (seq === saveSeq) {
        saving.value = false
      }
    }
  }

  return {
    loading,
    saving,
    loadError,
    codeText,
    groupName,
    weight,
    enabled,
    codeValidation,
    copyCode,
    saveSource,
  }
}
