<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useActivityTracker } from '@/composables/useActivityTracker'
import { useIncomingFiles } from '@/composables/useIncomingFiles'
import { useAppClientStore } from '@/stores/appServers'
import { useAuthStore } from '@/stores/auth'
import { useEventsStore } from '@/stores/events'
import { useThemeStore } from '@/stores/theme'
import { usePlayerStore } from '@/domains/music/player'
import AppDialogHost from '@/components/ui/AppDialogHost.vue'
import MdSnackbarHost from '@/components/ui/MdSnackbarHost.vue'
import { Button, Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, TooltipProvider } from '@/components/ui'

useThemeStore()
useActivityTracker()

const { t } = useI18n()
const appClientStore = useAppClientStore()
const authStore = useAuthStore()
const eventsStore = useEventsStore()
const playerStore = usePlayerStore()
const {
  unrecognizedFiles,
  processingIncoming,
  importUnrecognizedAs,
  dismissUnrecognized,
} = useIncomingFiles()

const activeUnrecognizedFile = computed(() => unrecognizedFiles.value[0] ?? null)
watch(
  () => authStore.user?.id,
  (uid) => {
    if (uid) {
      eventsStore.connect()
      if (appClientStore.isStandaloneApp) {
        void appClientStore.refreshSyncStatus()
      }
      if (authStore.hasModule('music')) {
        void playerStore.restoreRemoteQueue(false)
      }
    } else {
      eventsStore.disconnect()
    }
  },
  { immediate: true },
)

function handlePageHide(): void {
  eventsStore.disconnect()
}

function handlePageShow(event: PageTransitionEvent): void {
  if (event.persisted && authStore.isAuthenticated) {
    eventsStore.connect()
  }
}

onMounted(() => {
  window.addEventListener('pagehide', handlePageHide)
  window.addEventListener('pageshow', handlePageShow)
})

onBeforeUnmount(() => {
  window.removeEventListener('pagehide', handlePageHide)
  window.removeEventListener('pageshow', handlePageShow)
  eventsStore.disconnect()
})
</script>

<template>
  <TooltipProvider :delay-duration="250">
    <RouterView />
    <AppDialogHost />
    <MdSnackbarHost />
    <Dialog
      :open="activeUnrecognizedFile !== null"
      @update:open="(open) => { if (!open && activeUnrecognizedFile) void dismissUnrecognized(activeUnrecognizedFile) }"
    >
      <DialogContent v-if="activeUnrecognizedFile" class="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{{ t('incomingFiles.pickerTitle') }}</DialogTitle>
          <DialogDescription>
            {{ t('incomingFiles.pickerDesc') }}
          </DialogDescription>
        </DialogHeader>
        <div class="rounded-md bg-muted/60 px-3 py-2 font-mono text-xs break-all text-foreground">
          {{ activeUnrecognizedFile.filename }}
        </div>
        <div class="grid grid-cols-2 gap-2 pt-1">
          <Button
            v-for="domain in authStore.enabledModules"
            :key="domain"
            variant="secondary"
            :disabled="processingIncoming"
            @click="importUnrecognizedAs(activeUnrecognizedFile, domain)"
          >
            {{ t(`domains.${domain}`) }}
          </Button>
        </div>
        <div class="flex justify-end pt-1">
          <Button
            variant="ghost"
            size="sm"
            :disabled="processingIncoming"
            @click="dismissUnrecognized(activeUnrecognizedFile)"
          >
            {{ t('incomingFiles.dismissBtn') }}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  </TooltipProvider>
</template>
