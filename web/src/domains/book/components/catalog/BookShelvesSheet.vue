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
import { api } from '@/domains/book/api'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import { useCatalogStore } from '@/domains/book/store'
import type { ShelfDto } from '@/domains/book/types'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'

const props = withDefaults(
  defineProps<{
    open: boolean
    /** 'manage': Legado group CRUD; 'assign': add bookIds to a shelf group. */
    mode?: 'manage' | 'assign'
    bookIds?: readonly string[]
    subtitle?: string
  }>(),
  {
    mode: 'manage',
    bookIds: () => [],
    subtitle: '',
  },
)

const emit = defineEmits<{
  'update:open': [value: boolean]
  'select-shelf': [shelfId: string]
  assigned: [shelfId: string]
  mutated: []
}>()

const { t } = useI18n()
const catalogStore = useCatalogStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()

const newName = ref('')
const creating = ref(false)
const busyShelfId = ref<string | null>(null)
const assignedIds = ref<Set<string>>(new Set())

const isAssignMode = computed(() => props.mode === 'assign')

const sheetTitle = computed(() =>
  isAssignMode.value ? t('catalog.assignToGroup') : t('catalog.manageGroups'),
)

watch(
  () => props.open,
  (isOpen) => {
    if (!isOpen) return
    newName.value = ''
    assignedIds.value = new Set()
    void catalogStore.refreshSidebarData()
  },
)

async function handleCreateShelf(): Promise<void> {
  const trimmed = newName.value.trim()
  if (!trimmed || creating.value) return
  creating.value = true
  try {
    const created = await api.createShelf(trimmed)
    newName.value = ''
    if (isAssignMode.value && props.bookIds.length > 0) {
      await Promise.all(props.bookIds.map((bid) => api.addBookToShelf(created.id, bid)))
      snackbarStore.show(t('catalog.addedToShelfToast', { name: created.name }))
      await catalogStore.refreshSidebarData()
      emit('assigned', created.id)
      emit('mutated')
      emit('update:open', false)
      return
    }
    await catalogStore.refreshSidebarData()
    snackbarStore.show(t('collections.shelfCreated', { name: created.name }))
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

async function handleShelfClick(shelf: ShelfDto): Promise<void> {
  if (!isAssignMode.value) {
    emit('select-shelf', shelf.id)
    emit('update:open', false)
    return
  }
  if (props.bookIds.length === 0 || busyShelfId.value) return
  busyShelfId.value = shelf.id
  try {
    await Promise.all(props.bookIds.map((bid) => api.addBookToShelf(shelf.id, bid)))
    const next = new Set(assignedIds.value)
    next.add(shelf.id)
    assignedIds.value = next
    await catalogStore.refreshSidebarData()
    snackbarStore.show(t('catalog.addedToShelfToast', { name: shelf.name }))
    emit('assigned', shelf.id)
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

async function handleRenameShelf(shelf: ShelfDto): Promise<void> {
  const nextName = await dialogStore.prompt({
    title: t('collections.renameShelf'),
    message: t('collections.renameShelfPrompt'),
    initialValue: shelf.name,
  })
  if (!nextName || !nextName.trim() || nextName.trim() === shelf.name) return
  busyShelfId.value = shelf.id
  try {
    await api.renameShelf(shelf.id, nextName.trim())
    await catalogStore.refreshSidebarData()
    snackbarStore.show(t('collections.shelfRenamed'))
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

async function handleDeleteShelf(shelf: ShelfDto): Promise<void> {
  const confirmed = await dialogStore.confirm({
    title: t('collections.deleteShelf'),
    message: t('collections.confirmDeleteShelf', { name: shelf.name }),
    danger: true,
  })
  if (!confirmed) return
  busyShelfId.value = shelf.id
  try {
    await api.deleteShelf(shelf.id)
    if (catalogStore.activeSection === 'shelf' && catalogStore.activeShelfId === shelf.id) {
      catalogStore.selectSection('all')
    }
    await catalogStore.refreshSidebarData()
    snackbarStore.show(t('collections.shelfDeleted'))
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
        <!-- Quick Create Group Bar -->
        <form
          class="flex shrink-0 items-center gap-2 border-b border-border/40 bg-muted/25 px-5 py-3.5"
          @submit.prevent="handleCreateShelf"
        >
          <Input
            v-model="newName"
            :placeholder="
              isAssignMode
                ? t('catalog.createAndAssignPlaceholder')
                : t('nav.shelfNamePlaceholder')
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
            <span>{{ t('collections.createShelfBtn') }}</span>
          </Button>
        </form>

        <!-- Shelf Groups List -->
        <div class="flex-1 overflow-y-auto px-3 py-3">
          <div
            v-if="catalogStore.shelves.length === 0"
            class="px-4 py-10 text-center text-xs text-muted-foreground"
          >
            {{ t('catalog.emptyShelvesHint') }}
          </div>

          <div v-else class="space-y-1">
            <div
              v-for="shelf in catalogStore.shelves"
              :key="shelf.id"
              class="group flex items-center gap-2 rounded-xl px-2.5 py-2 transition-colors hover:bg-muted/70"
            >
              <button
                type="button"
                class="flex min-w-0 flex-1 cursor-pointer items-center gap-3 text-left outline-none"
                :disabled="busyShelfId === shelf.id"
                @click="handleShelfClick(shelf)"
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
                    {{ t('collections.bookCountUnit', { count: shelf.book_ids.length }) }}
                  </p>
                </div>
              </button>

              <!-- Assign Mode Trailing Indicator -->
              <div v-if="isAssignMode" class="shrink-0 pr-1">
                <LuLoader2
                  v-if="busyShelfId === shelf.id"
                  class="size-4 animate-spin text-primary"
                  aria-hidden="true"
                />
                <LuCheck
                  v-else-if="assignedIds.has(shelf.id)"
                  class="size-4 text-emerald-500"
                  aria-hidden="true"
                />
                <Button
                  v-else
                  size="icon-sm"
                  variant="ghost"
                  class="size-7 text-muted-foreground hover:text-primary"
                  @click="handleShelfClick(shelf)"
                >
                  <LuPlus class="size-4" aria-hidden="true" />
                </Button>
              </div>

              <!-- Manage Mode Edit / Delete Actions -->
              <div v-else class="flex shrink-0 items-center gap-0.5">
                <Button
                  size="icon-sm"
                  variant="ghost"
                  class="size-8 text-muted-foreground hover:text-foreground"
                  :disabled="busyShelfId === shelf.id"
                  :title="t('collections.renameShelf')"
                  :aria-label="t('collections.renameShelf')"
                  @click="handleRenameShelf(shelf)"
                >
                  <LuPencil class="size-3.5" aria-hidden="true" />
                </Button>
                <Button
                  size="icon-sm"
                  variant="ghost"
                  class="size-8 text-muted-foreground hover:text-destructive"
                  :disabled="busyShelfId === shelf.id"
                  :title="t('collections.deleteShelf')"
                  :aria-label="t('collections.deleteShelf')"
                  @click="handleDeleteShelf(shelf)"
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
