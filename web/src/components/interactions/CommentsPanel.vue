<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuMessageSquare,
  LuReply,
  LuSend,
  LuThumbsUp,
  LuTrash2,
} from 'vue-icons-plus/lu'
import {
  interactionsApi,
  resolveCommentAvatarUrl,
  type CommentAnchorType,
  type InteractionTargetScope,
  type LocalCommentDto,
  type PluginCommentItemDto,
  type PluginCommentsResponseDto,
} from '@/api/interactions'
import { Button, MdEmptyState, Spinner, Textarea } from '@/components/ui'
import { useSnackbarStore } from '@/stores/snackbar'
import type { MediaKind } from '@/types/api'

export type PluginCommentsLoader = (params: {
  page: number
  sort: 'hot' | 'latest'
  signal: AbortSignal
}) => Promise<PluginCommentsResponseDto>

interface RenderCommentNode {
  id: string
  author: string
  avatarUrl: string | null
  content: string
  createdAt?: string | null
  location?: string | null
  likes: number
  replyTo?: string | null
  canDelete: boolean
  parentId?: string | null
  replies: RenderCommentNode[]
}

const props = withDefaults(
  defineProps<{
    mediaKind: MediaKind
    targetScope: InteractionTargetScope
    targetKey: string
    subKey?: string
    anchorType?: CommentAnchorType
    anchorValue?: string
    pluginLoader?: PluginCommentsLoader | null
    pluginSourceName?: string
    quoteSnippet?: string
    compact?: boolean
    active?: boolean
  }>(),
  {
    subKey: '',
    anchorType: 'none',
    anchorValue: '',
    pluginLoader: null,
    pluginSourceName: '',
    quoteSnippet: '',
    compact: false,
    active: true,
  },
)

const emit = defineEmits<{
  'plugin-comments-loaded': [items: PluginCommentItemDto[]]
  'local-count-change': [count: number]
  'total-count-change': [count: number]
}>()

const { t } = useI18n()
const snackbar = useSnackbarStore()

type CommentTab = 'plugin' | 'local'

const hasPluginTab = computed(() => Boolean(props.pluginLoader))
const activeTab = ref<CommentTab>(props.pluginLoader ? 'plugin' : 'local')

const localItems = ref<LocalCommentDto[]>([])
const localTotal = ref(0)
const localPage = ref(1)
const localHasMore = ref(false)
const localLoading = ref(false)
const localLoadingMore = ref(false)
const localError = ref<string | null>(null)
const draftContent = ref('')
const posting = ref(false)
const replyingTo = ref<{ parentId: string; authorName: string } | null>(null)
const replyDraft = ref('')
const deletingIds = ref<Set<string>>(new Set())

const pluginItems = ref<PluginCommentItemDto[]>([])
const pluginTotal = ref<number | null>(null)
const pluginPage = ref(1)
const pluginHasMore = ref(false)
const pluginSort = ref<'hot' | 'latest'>('hot')
const pluginSupported = ref(true)
const pluginLoading = ref(false)
const pluginLoadingMore = ref(false)
const pluginError = ref<string | null>(null)
const resolvedPluginSourceName = ref('')

let localAbort: AbortController | null = null
let pluginAbort: AbortController | null = null
let localSeq = 0
let pluginSeq = 0
let loadedSignature = ''

function formatRelativeOrDate(raw?: string | null): string {
  if (!raw) return ''
  const dt = new Date(raw)
  if (Number.isNaN(dt.getTime())) return raw
  const diffSec = Math.floor((Date.now() - dt.getTime()) / 1000)
  if (diffSec >= 0 && diffSec < 60) return `${diffSec}s`
  if (diffSec >= 60 && diffSec < 3600) return `${Math.floor(diffSec / 60)}m`
  if (diffSec >= 3600 && diffSec < 86400) return `${Math.floor(diffSec / 3600)}h`
  if (diffSec >= 86400 && diffSec < 86400 * 30) return `${Math.floor(diffSec / 86400)}d`
  return `${dt.getFullYear()}-${String(dt.getMonth() + 1).padStart(2, '0')}-${String(dt.getDate()).padStart(2, '0')}`
}

function initialsFor(name: string): string {
  return Array.from(name.trim())[0]?.toUpperCase() || '?'
}

function mapLocalToRender(c: LocalCommentDto): RenderCommentNode {
  return {
    id: c.id,
    author: c.author_name,
    avatarUrl: null,
    content: c.content,
    createdAt: c.created_at,
    likes: 0,
    replyTo: c.reply_to_user_name ?? null,
    canDelete: c.can_delete,
    parentId: c.parent_id ?? null,
    replies: (c.replies ?? []).map(mapLocalToRender),
  }
}

function mapPluginToRender(c: PluginCommentItemDto): RenderCommentNode {
  return {
    id: c.id,
    author: c.author,
    avatarUrl: resolveCommentAvatarUrl(c),
    content: c.content,
    createdAt: c.created_at,
    location: c.location ?? null,
    likes: c.likes,
    replyTo: c.reply_to ?? null,
    canDelete: false,
    replies: (c.replies ?? []).map(mapPluginToRender),
  }
}

const activeRenderNodes = computed<RenderCommentNode[]>(() =>
  activeTab.value === 'plugin'
    ? pluginItems.value.map(mapPluginToRender)
    : localItems.value.map(mapLocalToRender),
)
const activeLoading = computed(() =>
  activeTab.value === 'plugin' ? pluginLoading.value : localLoading.value,
)
const activeLoadingMore = computed(() =>
  activeTab.value === 'plugin' ? pluginLoadingMore.value : localLoadingMore.value,
)
const activeError = computed(() =>
  activeTab.value === 'plugin' ? pluginError.value : localError.value,
)
const activeHasMore = computed(() =>
  activeTab.value === 'plugin' ? pluginHasMore.value : localHasMore.value,
)

const targetSignature = computed(() =>
  [
    props.mediaKind,
    props.targetScope,
    props.targetKey,
    props.subKey,
    props.anchorType,
    props.anchorValue,
    props.pluginLoader ? '1' : '0',
  ].join('|'),
)

async function loadLocalComments(page = 1, append = false): Promise<void> {
  if (!props.targetKey) return
  localAbort?.abort()
  const controller = new AbortController()
  localAbort = controller
  const seq = ++localSeq

  if (append) localLoadingMore.value = true
  else {
    localLoading.value = true
    localError.value = null
  }

  try {
    const res = await interactionsApi.listComments(
      {
        media_kind: props.mediaKind,
        target_scope: props.targetScope,
        target_key: props.targetKey,
        sub_key: props.subKey || undefined,
        anchor_type: props.anchorType !== 'none' ? props.anchorType : undefined,
        anchor_value: props.anchorValue || undefined,
        page,
        page_size: 20,
      },
      { signal: controller.signal },
    )
    if (seq !== localSeq) return
    localItems.value = append ? [...localItems.value, ...res.items] : res.items
    localTotal.value = res.total_with_replies
    localPage.value = res.page
    localHasMore.value = res.has_more
    emit('local-count-change', res.total_with_replies)
  } catch (err) {
    if (seq !== localSeq || (err instanceof Error && err.name === 'AbortError')) return
    localError.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === localSeq) {
      localLoading.value = false
      localLoadingMore.value = false
    }
  }
}

async function loadPluginComments(page = 1, append = false): Promise<void> {
  if (!props.pluginLoader) return
  pluginAbort?.abort()
  const controller = new AbortController()
  pluginAbort = controller
  const seq = ++pluginSeq

  if (append) pluginLoadingMore.value = true
  else {
    pluginLoading.value = true
    pluginError.value = null
  }

  try {
    const res = await props.pluginLoader({ page, sort: pluginSort.value, signal: controller.signal })
    if (seq !== pluginSeq) return
    pluginSupported.value = res.supported
    resolvedPluginSourceName.value = res.source_name || props.pluginSourceName || ''
    pluginItems.value = append ? [...pluginItems.value, ...res.items] : res.items
    pluginTotal.value = res.total ?? null
    pluginPage.value = res.page
    pluginHasMore.value = res.has_more
    emit('plugin-comments-loaded', pluginItems.value)
    if (!res.supported && !append) activeTab.value = 'local'
  } catch (err) {
    if (seq !== pluginSeq || (err instanceof Error && err.name === 'AbortError')) return
    pluginError.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === pluginSeq) {
      pluginLoading.value = false
      pluginLoadingMore.value = false
    }
  }
}

async function submitRootComment(): Promise<void> {
  const content = draftContent.value.trim()
  if (!content || posting.value || !props.targetKey) return
  posting.value = true
  try {
    const created = await interactionsApi.createComment({
      media_kind: props.mediaKind,
      target_scope: props.targetScope,
      target_key: props.targetKey,
      sub_key: props.subKey || undefined,
      anchor_type: props.anchorType !== 'none' ? props.anchorType : undefined,
      anchor_value: props.anchorValue || undefined,
      content,
    })
    localError.value = null
    localItems.value = [created, ...localItems.value]
    localTotal.value += 1
    draftContent.value = ''
    emit('local-count-change', localTotal.value)
    snackbar.show({ message: t('interactions.commentPostedToast') })
  } catch (err) {
    snackbar.show({ message: err instanceof Error ? err.message : String(err), tone: 'error' })
  } finally {
    posting.value = false
  }
}

async function submitReply(): Promise<void> {
  const target = replyingTo.value
  const content = replyDraft.value.trim()
  if (!target || !content || posting.value || !props.targetKey) return
  posting.value = true
  try {
    const created = await interactionsApi.createComment({
      media_kind: props.mediaKind,
      target_scope: props.targetScope,
      target_key: props.targetKey,
      sub_key: props.subKey || undefined,
      anchor_type: props.anchorType !== 'none' ? props.anchorType : undefined,
      anchor_value: props.anchorValue || undefined,
      parent_id: target.parentId,
      reply_to_user_name: target.authorName,
      content,
    })
    const parent = localItems.value.find((c) => c.id === target.parentId)
    if (parent) {
      parent.replies = [...(parent.replies ?? []), created]
      parent.reply_count = parent.replies.length
    }
    localTotal.value += 1
    replyDraft.value = ''
    replyingTo.value = null
    emit('local-count-change', localTotal.value)
    snackbar.show({ message: t('interactions.commentPostedToast') })
  } catch (err) {
    snackbar.show({ message: err instanceof Error ? err.message : String(err), tone: 'error' })
  } finally {
    posting.value = false
  }
}

async function handleDeleteLocal(id: string, parentId?: string | null): Promise<void> {
  if (deletingIds.value.has(id)) return
  deletingIds.value = new Set(deletingIds.value).add(id)
  try {
    await interactionsApi.deleteComment(id)
    if (parentId) {
      const parent = localItems.value.find((c) => c.id === parentId)
      if (parent?.replies) {
        parent.replies = parent.replies.filter((r) => r.id !== id)
        parent.reply_count = parent.replies.length
      }
      localTotal.value = Math.max(0, localTotal.value - 1)
    } else {
      const removed = localItems.value.find((c) => c.id === id)
      const delta = 1 + (removed?.reply_count ?? removed?.replies?.length ?? 0)
      localItems.value = localItems.value.filter((c) => c.id !== id)
      localTotal.value = Math.max(0, localTotal.value - delta)
    }
    emit('local-count-change', localTotal.value)
    snackbar.show({ message: t('interactions.commentDeletedToast') })
  } catch (err) {
    snackbar.show({ message: err instanceof Error ? err.message : String(err), tone: 'error' })
  } finally {
    const done = new Set(deletingIds.value)
    done.delete(id)
    deletingIds.value = done
  }
}

function reload(): void {
  if (!props.targetKey) return
  loadedSignature = targetSignature.value
  void loadLocalComments(1, false)
  if (props.pluginLoader) void loadPluginComments(1, false)
}

function handleLoadMore(): void {
  if (activeTab.value === 'plugin') void loadPluginComments(pluginPage.value + 1, true)
  else void loadLocalComments(localPage.value + 1, true)
}

watch(
  () => [props.active, targetSignature.value] as const,
  ([isActive, sig]) => {
    if (!props.targetKey) return
    if (sig !== loadedSignature) {
      activeTab.value = props.pluginLoader ? 'plugin' : 'local'
      pluginSupported.value = true
      localItems.value = []
      pluginItems.value = []
      replyingTo.value = null
      if (isActive) reload()
    } else if (isActive && !loadedSignature) {
      reload()
    }
  },
  { immediate: true },
)

watch(
  () => (pluginTotal.value ?? 0) + localTotal.value,
  (total) => {
    emit('total-count-change', total)
  },
  { immediate: true },
)

watch(pluginSort, () => {
  if (props.active && props.pluginLoader) void loadPluginComments(1, false)
})

onBeforeUnmount(() => {
  localAbort?.abort()
  pluginAbort?.abort()
})

defineExpose({ reload })
</script>

<template>
  <div class="flex min-h-0 flex-col gap-3" :class="compact ? 'text-xs' : 'text-sm'">
    <blockquote
      v-if="quoteSnippet"
      class="line-clamp-3 rounded-r-md border-l-2 border-primary/60 bg-muted/45 px-3 py-2 text-xs leading-relaxed text-muted-foreground"
    >
      {{ quoteSnippet }}
    </blockquote>

    <!-- Header Bar: Source Switch + Sort -->
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <div
          v-if="hasPluginTab && pluginSupported"
          role="tablist"
          class="inline-flex items-center rounded-md border border-border bg-muted/60 p-0.5"
        >
          <button
            v-for="tab in (['plugin', 'local'] as const)"
            :key="tab"
            type="button"
            role="tab"
            :aria-selected="activeTab === tab"
            class="cursor-pointer rounded-sm px-2.5 py-1 text-xs font-medium transition-colors"
            :class="
              activeTab === tab
                ? 'bg-background text-foreground shadow-xs'
                : 'text-muted-foreground hover:text-foreground'
            "
            @click="activeTab = tab"
          >
            {{
              tab === 'plugin'
                ? resolvedPluginSourceName || t('interactions.sourcePlugin')
                : t('interactions.sourceLocal')
            }}
            <span
              v-if="tab === 'plugin' ? pluginTotal !== null : localTotal > 0"
              class="ml-1 text-[11px] text-muted-foreground tabular-nums"
            >
              {{ tab === 'plugin' ? pluginTotal : localTotal }}
            </span>
          </button>
        </div>
        <h3 v-else class="flex items-center gap-1.5 text-sm font-semibold text-foreground">
          <LuMessageSquare class="size-4 text-primary" aria-hidden="true" />
          <span>{{ t('interactions.commentsTitle') }}</span>
          <span v-if="localTotal > 0" class="text-xs font-normal text-muted-foreground tabular-nums">
            ({{ localTotal }})
          </span>
        </h3>
      </div>

      <div v-if="activeTab === 'plugin' && hasPluginTab && pluginSupported" class="flex items-center gap-1">
        <Button
          v-for="s in (['hot', 'latest'] as const)"
          :key="s"
          size="xs"
          :variant="pluginSort === s ? 'secondary' : 'ghost'"
          @click="pluginSort = s"
        >
          {{ s === 'hot' ? t('interactions.sortHot') : t('interactions.sortLatest') }}
        </Button>
      </div>
    </div>

    <!-- Local Composer -->
    <form v-if="activeTab === 'local'" class="space-y-2" @submit.prevent="submitRootComment">
      <Textarea
        v-model="draftContent"
        :rows="compact ? 2 : 3"
        maxlength="2000"
        :placeholder="t('interactions.commentPlaceholder')"
        class="resize-none text-sm"
        @keydown.ctrl.enter.prevent="submitRootComment"
        @keydown.meta.enter.prevent="submitRootComment"
      />
      <div class="flex justify-end">
        <Button type="submit" size="sm" :loading="posting" :disabled="!draftContent.trim() || posting">
          <LuSend class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ t('interactions.submitComment') }}</span>
        </Button>
      </div>
    </form>

    <!-- Unified Comment Thread List -->
    <div v-if="activeLoading" class="flex items-center justify-center py-8">
      <Spinner />
    </div>
    <div
      v-else-if="activeError"
      class="flex items-center justify-between gap-2 rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-xs text-destructive"
    >
      <span class="min-w-0 truncate">{{ activeError }}</span>
      <Button size="xs" variant="outline" @click="reload">{{ t('common.refresh') }}</Button>
    </div>
    <MdEmptyState
      v-else-if="activeRenderNodes.length === 0"
      compact
      :icon="LuMessageSquare"
      :title="activeTab === 'plugin' ? t('interactions.noPluginComments') : t('interactions.noComments')"
    />
    <div v-else class="divide-y divide-border/50">
      <article v-for="item in activeRenderNodes" :key="item.id" class="flex gap-2.5 py-3">
        <img
          v-if="item.avatarUrl"
          :src="item.avatarUrl"
          :alt="item.author"
          loading="lazy"
          referrerpolicy="no-referrer"
          class="size-8 shrink-0 rounded-full bg-muted object-cover"
        />
        <div
          v-else
          class="flex size-8 shrink-0 items-center justify-center rounded-full text-xs font-semibold"
          :class="activeTab === 'local' ? 'bg-primary/15 text-primary' : 'bg-muted text-muted-foreground'"
        >
          {{ initialsFor(item.author) }}
        </div>

        <div class="min-w-0 flex-1 space-y-1">
          <div class="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs">
            <span class="font-medium text-foreground">{{ item.author }}</span>
            <span v-if="item.location" class="text-[11px] text-muted-foreground">{{ item.location }}</span>
            <span v-if="item.createdAt" class="text-[11px] text-muted-foreground">
              {{ formatRelativeOrDate(item.createdAt) }}
            </span>
          </div>

          <p class="leading-relaxed break-words whitespace-pre-wrap text-foreground/95">
            {{ item.content }}
          </p>

          <div class="flex items-center gap-3 pt-0.5 text-[11px] text-muted-foreground">
            <span v-if="item.likes > 0" class="inline-flex items-center gap-1 tabular-nums">
              <LuThumbsUp class="size-3" aria-hidden="true" />{{ item.likes }}
            </span>
            <template v-if="activeTab === 'local'">
              <button
                type="button"
                class="inline-flex cursor-pointer items-center gap-1 hover:text-foreground"
                @click="replyingTo = { parentId: item.id, authorName: item.author }; replyDraft = ''"
              >
                <LuReply class="size-3" aria-hidden="true" />{{ t('interactions.replyBtn') }}
              </button>
              <button
                v-if="item.canDelete"
                type="button"
                :disabled="deletingIds.has(item.id)"
                class="inline-flex cursor-pointer items-center gap-1 text-destructive/80 hover:text-destructive disabled:opacity-50"
                @click="handleDeleteLocal(item.id, null)"
              >
                <LuTrash2 class="size-3" aria-hidden="true" />{{ t('interactions.deleteBtn') }}
              </button>
            </template>
          </div>

          <!-- Inline Reply Form (Local) -->
          <form
            v-if="activeTab === 'local' && replyingTo?.parentId === item.id"
            class="mt-2 space-y-1.5 rounded-md border border-border/60 bg-muted/30 p-2"
            @submit.prevent="submitReply"
          >
            <Textarea
              v-model="replyDraft"
              rows="2"
              maxlength="2000"
              :placeholder="t('interactions.replyPlaceholder', { author: replyingTo.authorName })"
              class="resize-none text-xs"
            />
            <div class="flex justify-end gap-1.5">
              <Button type="button" size="xs" variant="ghost" @click="replyingTo = null">
                {{ t('interactions.cancelReply') }}
              </Button>
              <Button type="submit" size="xs" :loading="posting" :disabled="!replyDraft.trim() || posting">
                {{ t('interactions.submitComment') }}
              </Button>
            </div>
          </form>

          <!-- Replies Thread -->
          <div
            v-if="item.replies.length > 0"
            class="mt-2 space-y-2 rounded-md border border-border/40 bg-muted/35 px-2.5 py-2"
          >
            <div v-for="rep in item.replies" :key="rep.id" class="space-y-0.5 text-xs">
              <div class="flex flex-wrap items-center gap-1.5">
                <span class="font-medium text-foreground">{{ rep.author }}</span>
                <span v-if="rep.replyTo" class="text-[11px] text-muted-foreground">→ {{ rep.replyTo }}</span>
                <span v-if="rep.createdAt" class="text-[11px] text-muted-foreground">
                  {{ formatRelativeOrDate(rep.createdAt) }}
                </span>
                <template v-if="activeTab === 'local'">
                  <button
                    type="button"
                    class="ml-auto cursor-pointer text-[11px] text-muted-foreground hover:text-foreground"
                    @click="replyingTo = { parentId: item.id, authorName: rep.author }; replyDraft = ''"
                  >
                    {{ t('interactions.replyBtn') }}
                  </button>
                  <button
                    v-if="rep.canDelete"
                    type="button"
                    :disabled="deletingIds.has(rep.id)"
                    class="cursor-pointer text-[11px] text-destructive/80 hover:text-destructive disabled:opacity-50"
                    @click="handleDeleteLocal(rep.id, item.id)"
                  >
                    {{ t('interactions.deleteBtn') }}
                  </button>
                </template>
              </div>
              <p class="leading-relaxed break-words whitespace-pre-wrap text-foreground/90">
                {{ rep.content }}
              </p>
            </div>
          </div>
        </div>
      </article>

      <div v-if="activeHasMore" class="flex justify-center pt-3">
        <Button size="sm" variant="outline" :loading="activeLoadingMore" @click="handleLoadMore">
          {{ t('interactions.loadMore') }}
        </Button>
      </div>
    </div>
  </div>
</template>
