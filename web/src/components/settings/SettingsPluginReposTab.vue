<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  LuCheck,
  LuCopy,
  LuGlobe,
  LuPlus,
  LuStore,
  LuTrash2,
} from 'vue-icons-plus/lu'
import {
  extractApiError,
  isSafeHttpUrl,
} from '@/components/online-sources/types'
import {
  Button,
  FormField,
  MdEmptyState,
  Skeleton,
} from '@/components/ui'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import { getDomainPlugin } from '@/sources'
import { useSnackbarStore } from '@/stores/snackbar'
import type { MediaKind } from '@/types/api'
import { useCopyFeedback } from './clipboard'

const props = defineProps<{
  domain: MediaKind
}>()

const emit = defineEmits<{
  error: [message: string]
}>()

const { t } = useI18n()
const router = useRouter()
const snackbar = useSnackbarStore()
const { copiedKey, copyText } = useCopyFeedback()

const loading = ref(false)
const showSkeleton = useDelayedLoading(loading)
const saving = ref(false)
const repos = ref<string[]>([])
const showAddForm = ref(false)
const newRepoUrl = ref('')
const inputFieldRef = ref<InstanceType<typeof FormField> | null>(null)

const activeAdapter = computed(() =>
  getDomainPlugin(props.domain).onlineSources.getAdapter(),
)

async function loadRepos(): Promise<void> {
  if (!activeAdapter.value.listRepos) {
    repos.value = []
    return
  }
  emit('error', '')
  loading.value = true
  try {
    const res = await activeAdapter.value.listRepos()
    repos.value = [...(res.repos ?? [])]
  } catch (err) {
    emit('error', extractApiError(err))
  } finally {
    loading.value = false
  }
}

async function persistRepos(nextRepos: string[], toastMsg?: string): Promise<boolean> {
  if (!activeAdapter.value.updateRepos || saving.value) return false
  emit('error', '')
  saving.value = true
  try {
    const saved = await activeAdapter.value.updateRepos(nextRepos)
    repos.value = [...(saved.repos ?? [])]
    if (toastMsg) {
      snackbar.show({ message: toastMsg })
    }
    return true
  } catch (err) {
    const msg = extractApiError(err)
    emit('error', msg)
    snackbar.show({ message: msg, tone: 'error' })
    return false
  } finally {
    saving.value = false
  }
}

function openAddForm(): void {
  showAddForm.value = true
  void nextTick(() => {
    inputFieldRef.value?.focus()
  })
}

function closeAddForm(): void {
  showAddForm.value = false
  newRepoUrl.value = ''
}

async function handleAddRepo(): Promise<void> {
  const url = newRepoUrl.value.trim()
  if (!url) return
  if (!isSafeHttpUrl(url)) {
    snackbar.show({
      message: t('onlineSources.market.invalidRepoUrl'),
      tone: 'error',
    })
    return
  }
  if (repos.value.includes(url)) {
    closeAddForm()
    return
  }
  const ok = await persistRepos(
    [...repos.value, url],
    t('onlineSources.market.reposSavedToast'),
  )
  if (ok) {
    closeAddForm()
  }
}

async function handleRemoveRepo(idx: number): Promise<void> {
  const next = repos.value.filter((_, i) => i !== idx)
  await persistRepos(next, t('onlineSources.market.reposSavedToast'))
}

function goExploreStore(): void {
  void router.push({ path: `/${props.domain}/explore`, query: { tab: 'store' } })
}

watch(
  () => props.domain,
  () => {
    closeAddForm()
    void loadRepos()
  },
)

onMounted(() => {
  void loadRepos()
})
</script>

<template><div class="flex flex-col gap-4">
    <!-- Header & On-Demand Add Store Repository Card --><section class="rounded-lg bg-card p-4 sm:p-5">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div class="min-w-0 flex-1">
          <h3 class="text-sm font-medium text-foreground">
            {{ t('onlineSources.market.reposSectionTitle') }}
          </h3><p class="text-xs mt-0.5 text-muted-foreground">
            {{ t('settings.pluginReposHint') }}
          </p>
        </div><div class="flex shrink-0 items-center gap-2">
          <Button size="sm" v-if="!showAddForm" @click="openAddForm"><component :is="LuPlus" class="size-4 shrink-0" aria-hidden="true" />{{ t('onlineSources.market.addRepoBtn') }}</Button><Button variant="secondary" size="sm" @click="goExploreStore"><component :is="LuStore" class="size-4 shrink-0" aria-hidden="true" />{{ t('domainUi.exploreGoStoreBtn') }}</Button>
        </div>
      </div><form
        v-if="showAddForm"
        class="mt-4 flex flex-col gap-2 sm:flex-row sm:items-center"
        @submit.prevent="handleAddRepo"
        @keydown.esc.prevent="closeAddForm"
      >
        <div class="min-w-0 flex-1">
          <FormField size="sm" ref="inputFieldRef" v-model="newRepoUrl" type="url" :disabled="saving" :placeholder="t('onlineSources.market.repoInputPlaceholder')" :aria-label="t('onlineSources.market.repoInputPlaceholder')" />
        </div><div class="flex shrink-0 items-center justify-end gap-1.5">
          <Button variant="ghost" size="sm" type="button" :disabled="saving" @click="closeAddForm">{{ t('common.cancel') }}</Button><Button size="sm" type="submit" :disabled="saving || !newRepoUrl.trim()"><component :is="LuPlus" class="size-4 shrink-0" aria-hidden="true" />{{ t('common.confirm') }}</Button>
        </div>
      </form>
    </section><!-- Subscribed Repositories List --><div v-if="showSkeleton && repos.length === 0" class="space-y-2">
      <Skeleton :style="{ height: '48px' }" v-for="i in 2" :key="`repo-sk-${i}`" />
    </div><div
      v-else-if="repos.length > 0"
      class="divide-y divide-border/25 overflow-hidden rounded-lg bg-card"
    >
      <div
        v-for="(repoUrl, idx) in repos"
        :key="`${repoUrl}-${idx}`"
        class="flex min-h-13 items-center justify-between gap-2.5 px-4 py-2 sm:px-5"
      >
        <div class="flex min-w-0 flex-1 items-center gap-2.5">
          <LuGlobe class="h-4 w-4 shrink-0 text-primary" aria-hidden="true" /><span
            class="text-xs min-w-0 flex-1 truncate font-mono text-foreground"
            :title="repoUrl"
          >
            {{ repoUrl }}
          </span>
        </div><div class="flex shrink-0 items-center gap-0.5">
          <Button variant="ghost" size="icon-sm" :title="copiedKey === `repo-${idx}` ? t('common.copied') : t('common.copy')" :aria-label="copiedKey === `repo-${idx}` ? t('common.copied') : t('common.copy')" @click="copyText(`repo-${idx}`, repoUrl)"><component :is="copiedKey === `repo-${idx}` ? LuCheck : LuCopy" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="t('common.delete')" :disabled="saving" :aria-label="t('common.delete')" @click="handleRemoveRepo(idx)" class="text-muted-foreground hover:text-destructive"><component :is="LuTrash2" class="size-4" aria-hidden="true" /></Button>
        </div>
      </div>
    </div><MdEmptyState
      v-else-if="!loading"
      compact
      :icon="LuGlobe"
      :title="t('settings.pluginReposEmptyTitle')"
      :description="t('settings.pluginReposEmptyHint')"
    />
  </div></template>
