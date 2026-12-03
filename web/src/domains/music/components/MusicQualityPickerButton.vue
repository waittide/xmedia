<script setup lang="ts">
import { LuCheck, LuChevronDown } from 'vue-icons-plus/lu'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui'
import { useMusicI18n as useI18n } from '../i18n'
import { usePlayerStore } from '../player'
import type { TranscodeProfile } from '../types'

withDefaults(
  defineProps<{
    qualityOptions: Array<{ value: TranscodeProfile; label: string; shortLabel: string; trailing: string }>
    onlineQualityOptions: Array<{ value: string; label: string; shortLabel: string }>
    hasQualityMenuItems: boolean
    activeQualityLabel: string
    side?: 'top' | 'bottom'
    compact?: boolean
  }>(),
  {
    side: 'top',
    compact: false,
  },
)

const { t } = useI18n()
const playerStore = usePlayerStore()
</script>

<template>
  <DropdownMenu v-if="hasQualityMenuItems && activeQualityLabel">
    <DropdownMenuTrigger as-child>
      <Button
        variant="outline"
        size="xs"
        :title="t('player.qualityHeading')"
        :aria-label="`${t('player.qualityHeading')}: ${activeQualityLabel}`"
        class="shrink-0 gap-1 rounded-md font-medium"
        :class="compact ? 'h-7 px-1.5 text-[11px]' : 'h-7 px-2 text-xs'"
        @click.stop
      >
        <span class="max-w-16 truncate">{{ activeQualityLabel }}</span>
        <LuChevronDown class="size-3 shrink-0 opacity-65" aria-hidden="true" />
      </Button>
    </DropdownMenuTrigger>
    <DropdownMenuContent align="end" :side="side" class="min-w-[11rem]">
      <div
        class="text-[11px] font-medium flex items-center justify-between gap-2 px-2.5 py-1.5 text-muted-foreground"
      >
        <span>{{ t('player.qualityHeading') }}</span>
        <span v-if="playerStore.qualitySummary" class="font-mono text-[10px]">
          {{ playerStore.qualitySummary }}
        </span>
      </div>

      <template v-if="playerStore.currentLocalTrack">
        <DropdownMenuItem
          v-for="opt in qualityOptions"
          :key="opt.value"
          :class="playerStore.transcodeProfile === opt.value ? 'bg-accent font-medium' : ''"
          @select="playerStore.setTranscodeProfile(opt.value)"
        >
          <span class="flex-1 truncate">{{ opt.label }}</span>
          <span v-if="opt.trailing" class="ml-auto text-[11px] text-muted-foreground tabular-nums">
            {{ opt.trailing }}
          </span>
          <LuCheck
            v-if="playerStore.transcodeProfile === opt.value"
            class="ml-1.5 size-3.5 shrink-0 text-primary"
            aria-hidden="true"
          />
        </DropdownMenuItem>
      </template>

      <template v-else-if="playerStore.isCurrentOnline">
        <DropdownMenuItem
          v-for="opt in onlineQualityOptions"
          :key="opt.value"
          :class="
            (playerStore.currentOnlineItem?.selectedQuality ?? onlineQualityOptions[0]?.value) ===
            opt.value
              ? 'bg-accent font-medium'
              : ''
          "
          @select="playerStore.setOnlineQuality(opt.value)"
        >
          <span class="flex-1 truncate">{{ opt.label }}</span>
          <LuCheck
            v-if="
              (playerStore.currentOnlineItem?.selectedQuality ?? onlineQualityOptions[0]?.value) ===
              opt.value
            "
            class="ml-1.5 size-3.5 shrink-0 text-primary"
            aria-hidden="true"
          />
        </DropdownMenuItem>
      </template>
    </DropdownMenuContent>
  </DropdownMenu>
</template>
