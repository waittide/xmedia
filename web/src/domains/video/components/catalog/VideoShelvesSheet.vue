<script setup lang="ts">
import { ref, watch } from 'vue'
import { LuFolder, LuPencil, LuPlus, LuTrash2 } from 'vue-icons-plus/lu'
import {
  Button,
  Input,
  Sheet,
  SheetContent,
  SheetHeader,
  SheetTitle,
} from '@/components/ui'
import { api } from '@/domains/video/api'
import { useVideoI18n as useI18n } from '@/domains/video/i18n'
import { useVideoStore } from '@/domains/video/store'
import type { VideoShelfDto } from '@/domains/video/types'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'

const props = defineProps<{
  open: boolean
}>()

const emit = defineEmits<{
  'update:open': [value: boolean]
  'select-shelf': [shelfId: string]
  'deleted-shelf': [shelfId: string]
  mutated: []
}>()

const { t } = useI18n()
const videoStore = useVideoStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()

const newName = ref('')
const creating = ref(false)
const busyShelfId = ref<string | null>(null)

watch(
  () => props.open,
  (isOpen) => {
    if (!isOpen) return
    newName.value = ''
    void videoStore.refreshSidebar(true).catch(() => {})
  },
)

async function handleCreate(): Promise<void> {
  const trimmed = newName.value.trim()
  if (!trimmed || creating.value) return
  creating.value = true
  try {
    const created = await api.createShelf({ name: trimmed })
    newName.value = ''
    await videoStore.refreshSidebar(true)
    snackbarStore.show(t('catalog.shelfCreated', { name: created.shelf.name }))
    emit('mutated')
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    creating.value = false
  }
}

async function handleRename(shelf: VideoShelfDto): Promise<void> {
  const nextName = await dialogStore.prompt({
    title: t('catalog.renameShelf'),
    message: t('catalog.renameShelfPrompt'),
    initialValue: shelf.name,
  })
  if (!nextName || !nextName.trim() || nextName.trim() === shelf.name) return
  busyShelfId.value = shelf.id
  try {
    const detail = await api.getShelf(shelf.id)
    await api.updateShelf(shelf.id, {
      name: nextName.trim(),
      description: shelf.description,
      video_ids: detail.videos.map((v) => v.id),
    })
    await videoStore.refreshSidebar(true)
    snackbarStore.show(t('catalog.shelfRenamed'))
    emit('mutated')
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    busyShelfId.value = null
  }
}

async function handleDelete(shelf: VideoShelfDto): Promise<void> {
  const ok = await dialogStore.confirm({
    title: t('common.delete'),
    message: t('catalog.deleteShelfConfirm', { name: shelf.name }),
    danger: true,
  })
  if (!ok) return
  busyShelfId.value = shelf.id
  try {
    await api.deleteShelf(shelf.id)
    await videoStore.refreshSidebar(true)
    snackbarStore.show(t('catalog.shelfDeleted'))
    emit('deleted-shelf', shelf.id)
    emit('mutated')
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    busyShelfId.value = null
  }
}
</script>

<template>
  <Sheet :open="open" @update:open="emit('update:open', $event)">
    <SheetContent side="responsive" class="p-0 sm:max-w-md">
      <SheetHeader class="border-b border-border/50 px-5 py-4 pr-11">
        <SheetTitle>{{ t('catalog.manageGroups') }}</SheetTitle>
      </SheetHeader>

      <div class="flex flex-1 flex-col overflow-hidden">
        <form
          class="flex shrink-0 items-center gap-2 border-b border-border/40 bg-muted/25 px-5 py-3.5"
          @submit.prevent="handleCreate"
        >
          <Input
            v-model="newName"
            :placeholder="t('nav.shelfNamePlaceholder')"
            class="h-9 flex-1 text-sm"
            :disabled="creating"
          />
          <Button
            type="submit"
            size="sm"
            class="h-9 shrink-0"
            :disabled="!newName.trim() || creating"
            :loading="creating"
          >
            <LuPlus v-if="!creating" class="size-4 shrink-0" aria-hidden="true" />
            <span>{{ t('catalog.createShelfBtn') }}</span>
          </Button>
        </form>

        <div class="flex-1 overflow-y-auto px-3 py-3">
          <div
            v-if="videoStore.shelves.length === 0"
            class="px-4 py-10 text-center text-xs text-muted-foreground"
          >
            {{ t('catalog.emptyShelvesHint') }}
          </div>

          <div v-else class="space-y-1">
            <div
              v-for="shelf in videoStore.shelves"
              :key="shelf.id"
              class="group flex items-center gap-2 rounded-xl px-2.5 py-2 transition-colors hover:bg-muted/70"
            >
              <button
                type="button"
                class="flex min-w-0 flex-1 cursor-pointer items-center gap-3 text-left outline-none"
                :disabled="busyShelfId === shelf.id"
                @click="
                  emit('select-shelf', shelf.id);
                  emit('update:open', false)
                "
              >
                <span
                  class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
                >
                  <LuFolder class="size-4" aria-hidden="true" />
                </span>
                <div class="min-w-0 flex-1">
                  <p class="truncate text-sm font-medium text-foreground group-hover:text-primary">
                    {{ shelf.name }}
                  </p>
                  <p class="text-xs text-muted-foreground">
                    {{ t('common.videosCount', { count: shelf.video_count }) }}
                  </p>
                </div>
              </button>

              <div class="flex shrink-0 items-center gap-0.5">
                <Button
                  size="icon-sm"
                  variant="ghost"
                  class="size-8 text-muted-foreground hover:text-foreground"
                  :disabled="busyShelfId === shelf.id"
                  :title="t('catalog.renameShelf')"
                  @click="handleRename(shelf)"
                >
                  <LuPencil class="size-3.5" aria-hidden="true" />
                </Button>
                <Button
                  size="icon-sm"
                  variant="ghost"
                  class="size-8 text-muted-foreground hover:text-destructive"
                  :disabled="busyShelfId === shelf.id"
                  :title="t('common.delete')"
                  @click="handleDelete(shelf)"
                >
                  <LuTrash2 class="size-3.5" aria-hidden="true" />
                </Button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </SheetContent>
  </Sheet>
</template>
