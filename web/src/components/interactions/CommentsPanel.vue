<script setup lang="ts">
import { computed, ref, watch } from 'vue'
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

const props = withDefaults(
  defineProps<{
    mediaKind: MediaKind
    targetScope: InteractionTargetScope
    targetKey: string
    subKey?: string
    anchorType?: CommentAnchorType
    anchorValue?: string
    /** Optional loader for upstream plugin comments (read-only). */
    pluginLoader?: PluginCommentsLoader | null
    /** Optional source name badge when upstream comments are enabled. */
    pluginSourceName?: string
    /** Optional quoted excerpt (e.g. paragraph text for book paragraph comments). */
    quoteSnippet?: string
    /** Compact presentation for player/reader side drawers. */
    compact?: boolean
    /** Whether panel is actively visible (defers network fetch when hidden). */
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
}>()

const { t } = useI18n()
const snackbar = useSnackbarStore()

type CommentTab = 'plugin' | 'local'

const hasPluginTab = computed(() => Boolean(props.pluginLoader))
const activeTab = ref<CommentTab>(props.pluginLoader ? 'plugin' : 'local')

// Local comments state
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

// Plugin comments state
const pluginItems = ref<PluginCommentItemDto[]>([])
const pluginTotal = ref<number | null>(null)
const pluginSupported = ref(true)
const pluginSort = ref<'hot' | 'latest'>('hot')
const pluginPage = ref(1)
const pluginHasMore = ref(false)
const pluginLoading = ref(false)
const pluginLoadingMore = ref(false)
const pluginError = ref<string | null>(null)
const resolvedPluginSourceName = ref('')

let localAbort: AbortController | null = null
let pluginAbort: AbortController | null = null
let localSeq = 0
let pluginSeq = 0

function formatRelativeOrDate(raw?: string | null): string {
  if (!raw) return ''
  const dt = new Date(raw)
  if (Number.isNaN(dt.getTime())) return raw
  const diffSec = Math.floor((Date.now() - dt.getTime()) / 1000)
  if (diffSec >= 0 && diffSec < 60) return `${diffSec}s`
  if (diffSec >= 60 && diffSec < 3600) return `${Math.floor(diffSec / 60)}m`
  if (diffSec >= 3600 && diffSec < 86400) return `${Math.floor(diffSec / 3600)}h`
  if (diffSec >= 86400 && diffSec < 86400 * 30) return `${Math.floor(diffSec / 86400)}d`
  const y = dt.getFullYear()
  const m = String(dt.getMonth() + 1).padStart(2, '0')
  const d = String(dt.getDate()).padStart(2, '0')
  return `${y}-${m}-${d}`
}

function initialsFor(name: string): string {
  const clean = name.trim()
  if (!clean) return '?'
  return Array.from(clean)[0]?.toUpperCase() || '?'
}

async function loadLocalComments(page = 1, append = false): Promise<void> {
  if (!props.targetKey) return
  localAbort?.abort()
  const controller = new AbortController()
  localAbort = controller
  const seq = ++localSeq

  if (append) {
    localLoadingMore.value = true
  } else {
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

  if (append) {
    pluginLoadingMore.value = true
  } else {
    pluginLoading.value = true
    pluginError.value = null
  }

  try {
    const res = await props.pluginLoader({
      page,
      sort: pluginSort.value,
      signal: controller.signal,
    })
    if (seq !== pluginSeq) return
    pluginSupported.value = res.supported
    resolvedPluginSourceName.value = res.source_name || props.pluginSourceName || ''
    pluginItems.value = append ? [...pluginItems.value, ...res.items] : res.items
    pluginTotal.value = res.total ?? null
    pluginPage.value = res.page
    pluginHasMore.value = res.has_more
    emit('plugin-comments-loaded', pluginItems.value)
    // If upstream plugin doesn't implement getComments, smoothly fall back to local tab.
    if (!res.supported && !append) {
      activeTab.value = 'local'
    }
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
    localItems.value = [created, ...localItems.value]
    localTotal.value += 1
    draftContent.value = ''
    emit('local-count-change', localTotal.value)
    snackbar.show({ message: t('interactions.commentPostedToast') })
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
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
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    posting.value = false
  }
}

async function handleDeleteLocal(id: string, parentId?: string | null): Promise<void> {
  if (deletingIds.value.has(id)) return
  const next = new Set(deletingIds.value)
  next.add(id)
  deletingIds.value = next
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
      const delta = 1 + (removed?.replies?.length ?? 0)
      localItems.value = localItems.value.filter((c) => c.id !== id)
      localTotal.value = Math.max(0, localTotal.value - delta)
    }
    emit('local-count-change', localTotal.value)
    snackbar.show({ message: t('interactions.commentDeletedToast') })
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    const done = new Set(deletingIds.value)
    done.delete(id)
    deletingIds.value = done
  }
}

function reload(): void {
  if (!props.targetKey) return
  void loadLocalComments(1, false)
  if (props.pluginLoader) {
    void loadPluginComments(1, false)
  }
}

watch(
  () => [
    props.active,
    props.mediaKind,
    props.targetScope,
    props.targetKey,
    props.subKey,
    props.anchorType,
    props.anchorValue,
    Boolean(props.pluginLoader),
  ],
  ([isActive]) => {
    if (!props.pluginLoader) {
      activeTab.value = 'local'
    } else {
      activeTab.value = 'plugin'
    }
    if (!isActive || !props.targetKey) return
    localItems.value = []
    pluginItems.value = []
    replyingTo.value = null
    reload()
  },
  { immediate: true },
)

watch(pluginSort, () => {
  if (props.active && props.pluginLoader) {
    void loadPluginComments(1, false)
  }
})

defineExpose({ reload })
</script>

<template>
  <div class="flex min-h-0 flex-col gap-3" :class="compact ? 'text-xs' : 'text-sm'">
    <!-- Optional Quoted Excerpt (Book Paragraph Anchor) -->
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
            type="button"
            role="tab"
            :aria-selected="activeTab === 'plugin'"
            class="cursor-pointer rounded-sm px-2.5 py-1 text-xs font-medium transition-colors"
            :class="
              activeTab === 'plugin'
                ? 'bg-background text-foreground shadow-xs'
                : 'text-muted-foreground hover:text-foreground'
            "
            @click="activeTab = 'plugin'"
          >
            {{ resolvedPluginSourceName || t('interactions.sourcePlugin') }}
            <span
              v-if="pluginTotal !== null"
              class="ml-1 text-[11px] text-muted-foreground tabular-nums"
            >
              {{ pluginTotal }}
            </span>
          </button>
          <button
            type="button"
            role="tab"
            :aria-selected="activeTab === 'local'"
            class="cursor-pointer rounded-sm px-2.5 py-1 text-xs font-medium transition-colors"
            :class="
              activeTab === 'local'
                ? 'bg-background text-foreground shadow-xs'
                : 'text-muted-foreground hover:text-foreground'
            "
            @click="activeTab = 'local'"
          >
            {{ t('interactions.sourceLocal') }}
            <span v-if="localTotal > 0" class="ml-1 text-[11px] text-muted-foreground tabular-nums">
              {{ localTotal }}
            </span>
          </button>
        </div>
        <div v-else class="flex items-baseline gap-2">
          <h3 class="text-base font-semibold text-foreground">
            {{ t('interactions.commentsTitle') }}
          </h3>
          <span v-if="localTotal > 0" class="text-xs text-muted-foreground tabular-nums">
            {{ localTotal }}
          </span>
        </div>
      </div>

      <div
        v-if="activeTab === 'plugin' && hasPluginTab && pluginSupported"
        class="inline-flex items-center gap-1"
      >
        <Button
          size="xs"
          :variant="pluginSort === 'hot' ? 'secondary' : 'ghost'"
          @click="pluginSort = 'hot'"
        >
          {{ t('interactions.sortHot') }}
        </Button>
        <Button
          size="xs"
          :variant="pluginSort === 'latest' ? 'secondary' : 'ghost'"
          @click="pluginSort = 'latest'"
        >
          {{ t('interactions.sortLatest') }}
        </Button>
      </div>
    </div>

    <!-- Upstream Plugin Comments (Read-Only) -->
    <template v-if="activeTab === 'plugin' && hasPluginTab">
      <div v-if="pluginLoading && pluginItems.length === 0" class="flex items-center justify-center py-8">
        <Spinner />
      </div>
      <div
        v-else-if="pluginError"
        class="rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-xs text-destructive"
      >
        {{ pluginError }}
      </div>
      <MdEmptyState
        v-else-if="pluginItems.length === 0"
        compact
        :icon="LuMessageSquare"
        :title="t('interactions.noPluginComments')"
      />
      <div v-else class="space-y-3">
        <article
          v-for="item in pluginItems"
          :key="item.id"
          class="rounded-lg border border-border/70 bg-card/80 p-3"
        >
          <div class="flex items-start gap-2.5">
            <img
              v-if="resolveCommentAvatarUrl(item)"
              :src="resolveCommentAvatarUrl(item)!"
              alt=""
              loading="lazy"
              class="size-8 shrink-0 rounded-full border border-border/60 object-cover"
            />
            <span
              v-else
              class="flex size-8 shrink-0 items-center justify-center rounded-full bg-muted text-xs font-semibold text-muted-foreground"
            >
              {{ initialsFor(item.author) }}
            </span>
            <div class="min-w-0 flex-1 space-y-1">
              <div class="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                <span class="truncate text-xs font-semibold text-foreground">{{ item.author }}</span>
                <span
                  v-if="item.location"
                  class="rounded-sm bg-muted px-1.5 py-0.25 text-[10px] text-muted-foreground"
                >
                  {{ item.location }}
                </span>
                <span v-if="item.created_at" class="text-[11px] text-muted-foreground">
                  {{ formatRelativeOrDate(item.created_at) }}
                </span>
              </div>
              <p class="whitespace-pre-wrap break-words text-xs leading-relaxed text-foreground/95 sm:text-sm">
                {{ item.content }}
              </p>
              <div class="flex items-center gap-3 pt-0.5 text-[11px] text-muted-foreground">
                <span class="inline-flex items-center gap-1 tabular-nums">
                  <LuThumbsUp class="size-3" aria-hidden="true" />
                  {{ item.likes }}
                </span>
                <span v-if="item.reply_count > 0" class="tabular-nums">
                  {{ t('interactions.repliesCount', { count: item.reply_count }) }}
                </span>
              </div>

              <!-- Nested Upstream Replies -->
              <div
                v-if="item.replies && item.replies.length > 0"
                class="mt-2 space-y-2 rounded-md border border-border/50 bg-muted/45 p-2.5"
              >
                <div v-for="rep in item.replies" :key="rep.id" class="space-y-0.5 text-xs">
                  <div class="flex flex-wrap items-center gap-1.5">
                    <span class="font-medium text-foreground">{{ rep.author }}</span>
                    <span v-if="rep.reply_to" class="text-muted-foreground">
                      @{{ rep.reply_to }}
                    </span>
                    <span v-if="rep.created_at" class="text-[11px] text-muted-foreground">
                      {{ formatRelativeOrDate(rep.created_at) }}
                    </span>
                  </div>
                  <p class="whitespace-pre-wrap break-words text-foreground/90">
                    {{ rep.content }}
                  </p>
                </div>
              </div>
            </div>
          </div>
        </article>

        <div v-if="pluginHasMore" class="flex justify-center pt-1">
          <Button
            variant="outline"
            size="sm"
            :loading="pluginLoadingMore"
            @click="loadPluginComments(pluginPage + 1, true)"
          >
            {{ t('interactions.loadMore') }}
          </Button>
        </div>
      </div>
    </template>

    <!-- Local Site Comments (Interactive) -->
    <template v-else>
      <form
        class="space-y-2 rounded-lg border border-border/80 bg-card/70 p-2.5"
        @submit.prevent="submitRootComment"
        @keydown.stop
      >
        <Textarea
          v-model="draftContent"
          :rows="compact ? 2 : 3"
          maxlength="2000"
          :placeholder="t('interactions.commentPlaceholder')"
          class="min-h-14 resize-none border-0 bg-transparent p-1 text-xs shadow-none focus-visible:ring-0 sm:text-sm"
          @keydown.stop
        />
        <div class="flex items-center justify-end gap-2">
          <Button
            type="submit"
            size="xs"
            :loading="posting"
            :disabled="!draftContent.trim() || posting"
          >
            <LuSend class="size-3.5 shrink-0" aria-hidden="true" />
            {{ t('interactions.submitComment') }}
          </Button>
        </div>
      </form>

      <div v-if="localLoading && localItems.length === 0" class="flex items-center justify-center py-8">
        <Spinner />
      </div>
      <div
        v-else-if="localError"
        class="rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-xs text-destructive"
      >
        {{ localError }}
      </div>
      <MdEmptyState
        v-else-if="localItems.length === 0"
        compact
        :icon="LuMessageSquare"
        :title="t('interactions.noComments')"
      />
      <div v-else class="space-y-3">
        <article
          v-for="item in localItems"
          :key="item.id"
          class="rounded-lg border border-border/70 bg-card/80 p-3"
        >
          <div class="flex items-start gap-2.5">
            <span
              class="flex size-8 shrink-0 items-center justify-center rounded-full bg-primary/15 text-xs font-semibold text-primary"
            >
              {{ initialsFor(item.author_name) }}
            </span>
            <div class="min-w-0 flex-1 space-y-1">
              <div class="flex items-center justify-between gap-2">
                <div class="flex min-w-0 items-center gap-2">
                  <span class="truncate text-xs font-semibold text-foreground">
                    {{ item.author_name }}
                  </span>
                  <span class="shrink-0 text-[11px] text-muted-foreground">
                    {{ formatRelativeOrDate(item.created_at) }}
                  </span>
                </div>
                <div class="flex shrink-0 items-center gap-1">
                  <Button
                    variant="ghost"
                    size="xs"
                    class="h-6 px-1.5 text-[11px] text-muted-foreground"
                    @click="
                      replyingTo =
                        replyingTo?.parentId === item.id
                          ? null
                          : { parentId: item.id, authorName: item.author_name }
                    "
                  >
                    <LuReply class="size-3" aria-hidden="true" />
                    {{ t('interactions.replyBtn') }}
                  </Button>
                  <Button
                    v-if="item.can_delete"
                    variant="ghost"
                    size="icon-xs"
                    class="size-6 text-muted-foreground hover:text-destructive"
                    :loading="deletingIds.has(item.id)"
                    :aria-label="t('interactions.deleteBtn')"
                    @click="handleDeleteLocal(item.id, null)"
                  >
                    <LuTrash2 class="size-3" aria-hidden="true" />
                  </Button>
                </div>
              </div>

              <p class="whitespace-pre-wrap break-words text-xs leading-relaxed text-foreground/95 sm:text-sm">
                {{ item.content }}
              </p>

              <!-- Inline Reply Form -->
              <form
                v-if="replyingTo?.parentId === item.id"
                class="mt-2 space-y-2 rounded-md border border-border bg-background/80 p-2"
                @submit.prevent="submitReply"
                @keydown.stop
              >
                <Textarea
                  v-model="replyDraft"
                  :rows="2"
                  maxlength="2000"
                  :placeholder="t('interactions.replyPlaceholder', { author: replyingTo.authorName })"
                  class="min-h-12 resize-none border-0 bg-transparent p-1 text-xs shadow-none focus-visible:ring-0"
                  @keydown.stop
                />
                <div class="flex items-center justify-end gap-1.5">
                  <Button type="button" variant="ghost" size="xs" @click="replyingTo = null">
                    {{ t('interactions.cancelReply') }}
                  </Button>
                  <Button
                    type="submit"
                    size="xs"
                    :loading="posting"
                    :disabled="!replyDraft.trim() || posting"
                  >
                    {{ t('interactions.submitComment') }}
                  </Button>
                </div>
              </form>

              <!-- Local Replies -->
              <div
                v-if="item.replies && item.replies.length > 0"
                class="mt-2 space-y-2 rounded-md border border-border/50 bg-muted/45 p-2.5"
              >
                <div
                  v-for="rep in item.replies"
                  :key="rep.id"
                  class="flex items-start justify-between gap-2 text-xs"
                >
                  <div class="min-w-0 flex-1 space-y-0.5">
                    <div class="flex flex-wrap items-center gap-1.5">
                      <span class="font-medium text-foreground">{{ rep.author_name }}</span>
                      <span v-if="rep.reply_to_user_name" class="text-muted-foreground">
                        @{{ rep.reply_to_user_name }}
                      </span>
                      <span class="text-[11px] text-muted-foreground">
                        {{ formatRelativeOrDate(rep.created_at) }}
                      </span>
                    </div>
                    <p class="whitespace-pre-wrap break-words text-foreground/90">
                      {{ rep.content }}
                    </p>
                  </div>
                  <Button
                    v-if="rep.can_delete"
                    variant="ghost"
                    size="icon-xs"
                    class="size-6 shrink-0 text-muted-foreground hover:text-destructive"
                    :loading="deletingIds.has(rep.id)"
                    :aria-label="t('interactions.deleteBtn')"
                    @click="handleDeleteLocal(rep.id, item.id)"
                  >
                    <LuTrash2 class="size-3" aria-hidden="true" />
                  </Button>
                </div>
              </div>
            </div>
          </div>
        </article>

        <div v-if="localHasMore" class="flex justify-center pt-1">
          <Button
            variant="outline"
            size="sm"
            :loading="localLoadingMore"
            @click="loadLocalComments(localPage + 1, true)"
          >
            {{ t('interactions.loadMore') }}
          </Button>
        </div>
      </div>
    </template>
  </div>
</template>
