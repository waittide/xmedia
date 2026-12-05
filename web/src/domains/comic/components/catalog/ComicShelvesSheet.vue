<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import {
  LuCheck,
  LuFolder,
  LuLoader2,
  LuPencil,
  LuPlus,
  LuTrash2,
} from 'vue-icons-plus/lu'
import {
  Button,
  Input,
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from '@/components/ui'
import { api } from '@/domains/comic/api'
import { useComicI18n as useI18n } from '@/domains/comic/i18n'
import { useSidebarStore } from '@/domains/comic/store'
import type { ShelfDetailDto } from '@/domains/comic/types'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'

const props = withDefaults(
  defineProps<{
    open: boolean
    mode?: 'manage' | 'assign'
    seriesIds?: readonly string[]
    subtitle?: string
  }>(),
  {
    mode: 'manage',
    seriesIds: () => [],
    subtitle: '',
  },
)

const emit = defineEmits<{
  'update:open': [value: boolean]
  'select-shelf': [shelfId: string]
  'deleted-shelf': [shelfId: string]
  mutated: []
}>()

const { t } = useI18n()
const sidebarStore = useSidebarStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()

const newName = ref('')
const creating = ref(false)
const busyShelfId = ref<string | null>(null)
const assignedIds = ref<Set<string>>(new Set())

const isAssignMode = computed(() => props.mode === 'assign')

const sheetTitle = computed(() =>
  isAssignMode.value ? t('library.assignToGroup') : t('library.manageGroups'),
)

watch(
  () => props.open,
  (isOpen) => {
    if (!isOpen) return
    newName.value = ''
    assignedIds.value = new Set()
    void sidebarStore.refresh().catch(() => {})
  },
)

async function handleCreateShelf(): Promise<void> {
  const trimmed = newName.value.trim()
  if (!trimmed || creating.value) return
  creating.value = true
  try {
    const created = await api.createShelf({
      name: trimmed,
      series_ids: isAssignMode.value ? [...props.seriesIds] : [],
    })
    newName.value = ''
    await sidebarStore.refresh()
    if (isAssignMode.value && props.seriesIds.length > 0) {
      snackbarStore.show(t('library.addedToShelfToast', { name: created.name }))
      emit('mutated')
      emit('update:open', false)
      return
    }
    snackbarStore.show(t('library.shelfCreated', { name: created.name }))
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

async function handleShelfClick(item: ShelfDetailDto): Promise<void> {
  const shelf = item.shelf
  if (!isAssignMode.value) {
    emit('select-shelf', shelf.id)
    emit('update:open', false)
    return
  }
  if (props.seriesIds.length === 0 || busyShelfId.value) return
  busyShelfId.value = shelf.id
  try {
    const merged = Array.from(new Set([...shelf.series_ids, ...props.seriesIds]))
    await api.updateShelf(shelf.id, {
      name: shelf.name,
      description: shelf.description,
      series_ids: merged,
    })
    const next = new Set(assignedIds.value)
    next.add(shelf.id)
    assignedIds.value = next
    await sidebarStore.refresh()
    snackbarStore.show(t('library.addedToShelfToast', { name: shelf.name }))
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

async function handleRenameShelf(item: ShelfDetailDto): Promise<void> {
  const shelf = item.shelf
  const nextName = await dialogStore.prompt({
    title: t('library.renameShelf'),
    message: t('library.renameShelfPrompt'),
    initialValue: shelf.name,
  })
  if (!nextName || !nextName.trim() || nextName.trim() === shelf.name) return
  busyShelfId.value = shelf.id
  try {
    await api.updateShelf(shelf.id, {
      name: nextName.trim(),
      description: shelf.description,
      series_ids: shelf.series_ids,
    })
    await sidebarStore.refresh()
    snackbarStore.show(t('library.shelfRenamed'))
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

async function handleDeleteShelf(item: ShelfDetailDto): Promise<void> {
  const shelf = item.shelf
  const confirmed = await dialogStore.confirm({
    title: t('library.deleteShelfConfirmTitle'),
    message: t('library.deleteShelfConfirmDesc', { name: shelf.name }),
    danger: true,
  })
  if (!confirmed) return
  busyShelfId.value = shelf.id
  try {
    await api.deleteShelf(shelf.id)
    await sidebarStore.refresh()
    snackbarStore.show(t('library.shelfDeleted'))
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
        <SheetTitle class="truncate">{{ sheetTitle }}</SheetTitle>
        <SheetDescription v-if="subtitle" class="truncate">
          {{ subtitle }}
        </SheetDescription>
      </SheetHeader>

      <div class="flex flex-1 flex-col overflow-hidden">
        <form
          class="flex shrink-0 items-center gap-2 border-b border-border/40 bg-muted/25 px-5 py-3.5"
          @submit.prevent="handleCreateShelf"
        >
          <Input
            v-model="newName"
            :placeholder="
              isAssignMode
                ? t('library.createAndAssignPlaceholder')
                : t('library.shelfNamePlaceholder')
            "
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
            <span>{{ t('library.createShelfBtn') }}</span>
          </Button>
        </form>

        <div class="flex-1 overflow-y-auto px-3 py-3">
          <div
            v-if="sidebarStore.shelves.length === 0"
            class="px-4 py-10 text-center text-xs text-muted-foreground"
          >
            {{ t('library.emptyShelvesHint') }}
          </div>

          <div v-else class="space-y-1">
            <div
              v-for="item in sidebarStore.shelves"
              :key="item.shelf.id"
              class="group flex items-center gap-2 rounded-xl px-2.5 py-2 transition-colors hover:bg-muted/70"
            >
              <button
                type="button"
                class="flex min-w-0 flex-1 cursor-pointer items-center gap-3 text-left outline-none"
                :disabled="busyShelfId === item.shelf.id"
                @click="handleShelfClick(item)"
              >
                <span
                  class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
                >
                  <LuFolder class="size-4" aria-hidden="true" />
                </span>
                <div class="min-w-0 flex-1">
                  <p class="truncate text-sm font-medium text-foreground group-hover:text-primary">
                    {{ item.shelf.name }}
                  </p>
                  <p class="text-xs text-muted-foreground">
                    {{ t('library.collectionCount', { count: item.shelf.series_ids.length }) }}
                  </p>
                </div>
              </button>

              <div v-if="isAssignMode" class="shrink-0 pr-1">
                <LuLoader2
                  v-if="busyShelfId === item.shelf.id"
                  class="size-4 animate-spin text-primary"
                  aria-hidden="true"
                />
                <LuCheck
                  v-else-if="assignedIds.has(item.shelf.id)"
                  class="size-4 text-emerald-500"
                  aria-hidden="true"
                />
                <Button
                  v-else
                  size="icon-sm"
                  variant="ghost"
                  class="size-7 text-muted-foreground hover:text-primary"
                  @click="handleShelfClick(item)"
                >
                  <LuPlus class="size-4" aria-hidden="true" />
                </Button>
              </div>

              <div v-else class="flex shrink-0 items-center gap-0.5">
                <Button
                  size="icon-sm"
                  variant="ghost"
                  class="size-8 text-muted-foreground hover:text-foreground"
                  :disabled="busyShelfId === item.shelf.id"
                  :title="t('library.renameShelf')"
                  @click="handleRenameShelf(item)"
                >
                  <LuPencil class="size-3.5" aria-hidden="true" />
                </Button>
                <Button
                  size="icon-sm"
                  variant="ghost"
                  class="size-8 text-muted-foreground hover:text-destructive"
                  :disabled="busyShelfId === item.shelf.id"
                  :title="t('library.deleteShelfConfirmTitle')"
                  @click="handleDeleteShelf(item)"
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
