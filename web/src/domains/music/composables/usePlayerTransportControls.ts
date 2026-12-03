import { computed, ref } from 'vue'
import { useSnackbarStore } from '@/stores/snackbar'
import { api } from '../api'
import { downloadQueueItem } from '../download'
import { useMusicI18n } from '../i18n'
import { usePlayerStore } from '../player'
import type { TranscodeProfile } from '../types'

export function usePlayerTransportControls() {
  const { t } = useMusicI18n()
  const snackbar = useSnackbarStore()
  const playerStore = usePlayerStore()

  const scrubPreviewSecs = ref<number | null>(null)
  const savingBookmark = ref(false)
  const downloadingCurrent = ref(false)

  const displayTimeSecs = computed(() => scrubPreviewSecs.value ?? playerStore.currentTimeSecs)

  const playModeTitle = computed(() => {
    if (playerStore.playMode === 'loop_one') return t('player.modeLoopOne')
    if (playerStore.playMode === 'shuffle') return t('player.modeShuffle')
    return t('player.modeSequence')
  })

  function formatOnlineQuality(raw: string): { label: string; shortLabel: string } {
    const key = raw.trim().toLowerCase()
    switch (key) {
      case 'standard':
        return { label: `${t('player.onlineQualityStandard')} (128k)`, shortLabel: t('player.onlineQualityStandard') }
      case 'higher':
        return { label: `${t('player.onlineQualityHigher')} (192k)`, shortLabel: t('player.onlineQualityHigher') }
      case 'exhigh':
        return { label: `${t('player.onlineQualityExhigh')} (320k)`, shortLabel: t('player.onlineQualityExhigh') }
      case 'lossless':
        return { label: `${t('player.onlineQualityLossless')} (FLAC)`, shortLabel: t('player.onlineQualityLossless') }
      case 'hires':
        return { label: t('player.onlineQualityHires'), shortLabel: t('player.onlineQualityHires') }
      case 'jyeffect':
      case 'sky':
        return { label: t('player.onlineQualitySpatial'), shortLabel: t('player.onlineQualitySpatial') }
      case 'jymaster':
        return { label: t('player.onlineQualityMaster'), shortLabel: t('player.onlineQualityMaster') }
      case '128':
        return { label: `${t('player.onlineQualityStandard')} (128k)`, shortLabel: '128k' }
      case '192':
        return { label: `${t('player.onlineQualityHigher')} (192k)`, shortLabel: '192k' }
      case '256':
        return { label: `${t('player.onlineQualityHigher')} (256k)`, shortLabel: '256k' }
      case '320':
        return { label: `${t('player.onlineQualityExhigh')} (320k)`, shortLabel: '320k' }
      case '740':
        return { label: `${t('player.onlineQualityLossless')} (FLAC)`, shortLabel: t('player.onlineQualityLossless') }
      case '999':
        return { label: `${t('player.onlineQualityHires')} (FLAC)`, shortLabel: t('player.onlineQualityHires') }
      default: {
        const display = /^\d+$/.test(raw) ? `${raw}k` : raw.toUpperCase()
        return { label: display, shortLabel: display }
      }
    }
  }

  const qualityOptions = computed(() => [
    {
      value: 'raw' as TranscodeProfile,
      label: t('player.qualityRaw'),
      shortLabel: t('player.qualityRawShort'),
      trailing:
        playerStore.currentLocalTrack && playerStore.transcodeProfile === 'raw'
          ? playerStore.qualitySummary
          : '',
    },
    { value: 'opus128' as TranscodeProfile, label: t('player.qualityOpus128'), shortLabel: '128k', trailing: '' },
    { value: 'mp3192' as TranscodeProfile, label: t('player.qualityMp3192'), shortLabel: '192k', trailing: '' },
    { value: 'mp3320' as TranscodeProfile, label: t('player.qualityMp3320'), shortLabel: '320k', trailing: '' },
    { value: 'aac256' as TranscodeProfile, label: t('player.qualityAac256'), shortLabel: '256k', trailing: '' },
  ])

  const onlineQualityOptions = computed(() => {
    const tr = playerStore.currentTrack
    if (!tr || tr.kind !== 'online') return []
    return tr.qualities.map((q) => {
      const formatted = formatOnlineQuality(q)
      return {
        value: q,
        label: formatted.label,
        shortLabel: formatted.shortLabel,
      }
    })
  })

  const hasQualityMenuItems = computed(() => {
    if (playerStore.currentLocalTrack) return true
    return playerStore.isCurrentOnline && onlineQualityOptions.value.length > 0
  })

  const activeQualityLabel = computed(() => {
    if (playerStore.currentLocalTrack) {
      const found = qualityOptions.value.find((o) => o.value === playerStore.transcodeProfile)
      return found?.shortLabel ?? t('player.qualityRawShort')
    }
    if (playerStore.isCurrentOnline) {
      const cur =
        playerStore.currentOnlineItem?.selectedQuality ?? onlineQualityOptions.value[0]?.value
      if (!cur) return ''
      const found = onlineQualityOptions.value.find((o) => o.value === cur)
      return found?.shortLabel ?? formatOnlineQuality(cur).shortLabel
    }
    return ''
  })

  async function saveCurrentBookmark(): Promise<void> {
    const tr = playerStore.currentLocalTrack
    if (!tr || savingBookmark.value) return
    savingBookmark.value = true
    try {
      await api.saveBookmark(tr.id, Math.round(playerStore.currentTimeSecs * 1000))
      snackbar.show({ message: t('player.bookmarkSaved') })
    } catch (err) {
      snackbar.show({
        message: err instanceof Error ? err.message : t('player.playbackError'),
        tone: 'error',
      })
    } finally {
      savingBookmark.value = false
    }
  }

  async function handleDownloadCurrent(): Promise<void> {
    const item = playerStore.currentItem
    if (!item || downloadingCurrent.value) return
    downloadingCurrent.value = true
    const title = playerStore.currentTrack?.title || ''
    try {
      await downloadQueueItem(item)
      snackbar.show({ message: t('online.downloadStartedToast', { title }) })
    } catch (err) {
      snackbar.show({
        message: t('online.downloadFailedToast', {
          message: err instanceof Error ? err.message : String(err),
        }),
        tone: 'error',
      })
    } finally {
      downloadingCurrent.value = false
    }
  }

  return {
    playerStore,
    scrubPreviewSecs,
    savingBookmark,
    downloadingCurrent,
    displayTimeSecs,
    playModeTitle,
    qualityOptions,
    onlineQualityOptions,
    hasQualityMenuItems,
    activeQualityLabel,
    saveCurrentBookmark,
    handleDownloadCurrent,
  }
}
