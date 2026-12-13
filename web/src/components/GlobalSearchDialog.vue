<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { LuArrowRight, LuSearch, LuX } from 'vue-icons-plus/lu'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DomainIcons,
  Separator,
} from '@/components/ui'
import { useAuthStore } from '@/stores/auth'
import { useDomainStore } from '@/stores/domain'
import { useThemeStore } from '@/stores/theme'
import type { MediaKind } from '@/types/api'

const props = defineProps<{
  open: boolean
}>()

const emit = defineEmits<{
  'update:open': [value: boolean]
}>()

const { t } = useI18n()
const router = useRouter()
const authStore = useAuthStore()
const domainStore = useDomainStore()
const themeStore = useThemeStore()

const query = ref('')
const inputRef = ref<HTMLInputElement | null>(null)

watch(
  () => props.open,
  async (isOpen) => {
    if (!isOpen) return
    await nextTick()
    inputRef.value?.focus()
    inputRef.value?.select()
  },
)

const trimmedQuery = computed(() => query.value.trim())

const allDomains: MediaKind[] = ['book', 'comic', 'video', 'music']

const availableDomains = computed<MediaKind[]>(() =>
  allDomains.filter((d) => authStore.hasModule(d)),
)

const onlineQuickActions = computed(() => {
  const q = trimmedQuery.value
  if (!q) return []
  const titleKeyMap: Record<MediaKind, string> = {
    book: 'globalSearch.onlineBookSearchTitle',
    comic: 'globalSearch.onlineComicSearchTitle',
    music: 'globalSearch.onlineMusicSearchTitle',
    video: 'globalSearch.onlineVideoSearchTitle',
  }
  const subtitleKeyMap: Record<MediaKind, string> = {
    book: 'globalSearch.onlineBookSearchSubtitle',
    comic: 'globalSearch.onlineComicSearchSubtitle',
    music: 'globalSearch.onlineMusicSearchSubtitle',
    video: 'globalSearch.onlineVideoSearchSubtitle',
  }
  return availableDomains.value.map((kind) => ({
    kind,
    title: t(titleKeyMap[kind], { query: q }),
    subtitle: t(subtitleKeyMap[kind]),
  }))
})

function close(): void {
  emit('update:open', false)
}

async function goDomain(kind: MediaKind): Promise<void> {
  domainStore.setActiveDomain(kind)
  themeStore.rememberActiveDomain(kind)
  await router.push(`/${kind}/library`)
  close()
}

async function goOnlineSearch(kind: MediaKind): Promise<void> {
  const q = trimmedQuery.value
  if (!q) return
  domainStore.setActiveDomain(kind)
  themeStore.rememberActiveDomain(kind)
  await router.push({
    path: `/${kind}/library`,
    query: { q, scope: 'online' },
  })
  close()
}

function onSubmit(): void {
  const q = trimmedQuery.value
  if (!q) return
  const target = availableDomains.value.includes(domainStore.activeDomain)
    ? domainStore.activeDomain
    : availableDomains.value[0]
  if (target) {
    goOnlineSearch(target)
  }
}
</script>

<template>
  <Dialog :open="open" @update:open="(val) => emit('update:open', val)">
    <DialogContent
      mobile-page
      :show-close-button="false"
      class="flex flex-col gap-0 overflow-hidden p-0 sm:max-w-lg"
    >
      <DialogHeader class="command-header"><DialogTitle>{{ t('common.search') }}</DialogTitle></DialogHeader>

      <!-- Command Input Header -->
      <form
        class="flex shrink-0 items-center border-b border-border px-3"
        @submit.prevent="onSubmit"
      >
        <LuSearch class="mr-2 size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <input
          ref="inputRef"
          v-model="query"
          type="text"
          :placeholder="t('common.search') + '...'"
          :aria-label="t('common.search')"
          class="flex h-11 min-w-0 flex-1 bg-transparent py-3 text-base sm:text-sm text-foreground placeholder:text-muted-foreground outline-none"
        />
        <button
          v-if="query"
          type="button"
          class="rounded-sm p-1 text-muted-foreground hover:bg-accent hover:text-foreground cursor-pointer"
          :aria-label="t('common.clear')"
          @click="query = ''; inputRef?.focus()"
        >
          <LuX class="size-3.5" aria-hidden="true" />
        </button>
        <kbd
          class="ml-1.5 hidden rounded border border-border bg-muted px-1.5 py-0.5 font-mono text-[10px] font-medium text-muted-foreground sm:inline-block"
        >
          ESC
        </kbd>
      </form>

      <!-- Command Body -->
      <div class="min-h-0 max-h-[60dvh] overflow-y-auto p-2">
        <!-- Online Quick Actions when query is non-empty -->
        <div v-if="onlineQuickActions.length > 0" class="mb-2">
          <p class="px-2 py-1.5 text-xs font-medium text-muted-foreground">
            {{ t('globalSearch.onlineSources') }}
          </p>
          <div class="flex flex-col gap-0.5">
            <button
              v-for="item in onlineQuickActions"
              :key="'online-' + item.kind"
              type="button"
              class="flex w-full cursor-pointer items-center gap-2.5 rounded-md px-2.5 py-2 text-left text-sm transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:bg-accent focus-visible:outline-none"
              @click="goOnlineSearch(item.kind)"
            >
              <DomainIcons :kind="item.kind" active class="size-4 shrink-0 text-muted-foreground" />
              <div class="min-w-0 flex-1">
                <p class="truncate font-medium text-foreground">{{ item.title }}</p>
                <p class="truncate text-xs text-muted-foreground">{{ item.subtitle }}</p>
              </div>
              <LuArrowRight class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
            </button>
          </div>
          <Separator class="my-2" />
        </div>

        <!-- Quick Domain Navigation -->
        <div>
          <p class="px-2 py-1.5 text-xs font-medium text-muted-foreground">
            {{ t('globalSearch.quickNavigation') }}
          </p>
          <div class="grid grid-cols-2 gap-1">
            <button
              v-for="kind in availableDomains"
              :key="'nav-' + kind"
              type="button"
              class="flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-2 text-left text-sm transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:bg-accent focus-visible:outline-none"
              @click="goDomain(kind)"
            >
              <DomainIcons :kind="kind" :active="domainStore.activeDomain === kind" class="size-4 shrink-0 text-muted-foreground" />
              <span class="truncate font-medium">{{ t(`app.domains.${kind}`) }}</span>
            </button>
          </div>
        </div>
      </div>
    </DialogContent>
  </Dialog>
</template>
