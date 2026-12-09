<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { LuBookOpen, LuCheck, LuCloud, LuDownload } from 'vue-icons-plus/lu'
import type { OpdsDownloadLinkDto, OpdsEntryDto } from '@/api/appHost'
import { Button, Sheet, SheetContent, SheetHeader, SheetTitle } from '@/components/ui'
import { formatOpdsUpdatedDate, opdsImportKey, type TaggedOpdsEntry } from './opdsLabels'

defineProps<{
  item: TaggedOpdsEntry | null
  coverFailed: Record<string, boolean>
  importingKeys: Record<string, boolean>
  importedKeys: Record<string, boolean>
}>()

const emit = defineEmits<{
  close: []
  import: [sourceId: string, entry: OpdsEntryDto, dl: OpdsDownloadLinkDto]
  'cover-error': [key: string]
}>()

const { t, locale } = useI18n()
</script>

<template>
  <Sheet :open="Boolean(item)" @update:open="(v: boolean) => { if (!v) emit('close') }"><SheetContent side="responsive" class="sm:max-w-md p-0"><SheetHeader><SheetTitle class="truncate pr-6">{{ item?.entry.title || '' }}</SheetTitle></SheetHeader><div class="flex-1 overflow-y-auto p-5">
    <template v-if="item">
      <div class="space-y-5">
        <!-- Top Hero: Fixed 2:3 Cover (self-start prevents flex stretching) + Meta & Primary Action -->
        <div class="flex items-start gap-4">
          <div
            class="book-shadow relative aspect-[2/3] w-24 shrink-0 self-start overflow-hidden rounded-md bg-muted sm:w-28"
          >
            <img
              v-if="
                item.entry.cover_url &&
                !coverFailed[`${item.sourceId}:${item.entry.id}`]
              "
              :src="item.entry.cover_url"
              :alt="item.entry.title"
              class="absolute inset-0 block h-full w-full object-cover"
              @error="emit('cover-error', `${item.sourceId}:${item.entry.id}`)"
            />
            <div
              v-else
              class="flex h-full w-full items-center justify-center text-muted-foreground/50"
            >
              <LuBookOpen class="h-8 w-8" />
            </div>
          </div>

          <div class="flex min-w-0 flex-1 flex-col gap-2.5">
            <div class="flex flex-wrap items-center gap-1.5">
              <span
                class="text-[11px] font-medium inline-flex items-center gap-1 rounded-full bg-muted px-2.5 py-0.5 text-muted-foreground"
              >
                <LuCloud class="h-3 w-3 shrink-0" aria-hidden="true" />
                <span class="truncate">{{ item.sourceName }}</span>
              </span>
              <span
                v-if="item.entry.updated"
                class="text-[11px] font-medium rounded-full bg-muted px-2.5 py-0.5 text-muted-foreground"
              >
                {{ formatOpdsUpdatedDate(item.entry.updated, String(locale)) }}
              </span>
            </div>

            <!-- Quick Primary Import Button when at least one format exists -->
            <div v-if="item.entry.downloads[0]" class="flex flex-wrap items-center gap-2 pt-1">
              <Button
                variant="default"
                size="sm"
                :disabled="
                  Boolean(
                    importingKeys[opdsImportKey(item.sourceId, item.entry.downloads[0].href)],
                  )
                "
                @click="emit('import', item.sourceId, item.entry, item.entry.downloads[0])"
              >
                <component
                  :is="
                    importedKeys[opdsImportKey(item.sourceId, item.entry.downloads[0].href)]
                      ? LuCheck
                      : LuDownload
                  "
                  class="size-4 shrink-0"
                  aria-hidden="true"
                />
                <span>{{
                  importingKeys[opdsImportKey(item.sourceId, item.entry.downloads[0].href)]
                    ? t('repository.importingBtn')
                    : importedKeys[opdsImportKey(item.sourceId, item.entry.downloads[0].href)]
                      ? t('repository.importedBtn')
                      : `${t('repository.importBtn')} (${(item.entry.downloads[0].format || 'FILE').toUpperCase()})`
                }}</span>
              </Button>
            </div>
          </div>
        </div>

        <!-- Summary Block (full width below cover for comfortable reading) -->
        <div
          v-if="item.entry.summary"
          class="rounded-lg bg-card px-4 py-3"
        >
          <p class="text-xs whitespace-pre-line leading-relaxed text-muted-foreground">
            {{ item.entry.summary }}
          </p>
        </div>

        <!-- Available Formats List -->
        <div class="space-y-2">
          <h4 class="text-xs font-medium text-muted-foreground">
            {{ t('repository.opdsFormats') }}
          </h4>
          <div
            v-if="item.entry.downloads.length === 0"
            class="text-xs rounded-lg bg-muted p-4 text-center text-muted-foreground"
          >
            {{ t('repository.opdsNoDownload') }}
          </div>
          <div v-else class="space-y-2">
            <div
              v-for="dl in item.entry.downloads"
              :key="dl.href"
              class="flex items-center justify-between gap-3 rounded-lg bg-muted px-3.5 py-2.5"
            >
              <div class="min-w-0">
                <div class="flex items-center gap-2">
                  <span
                    class="text-[11px] font-medium rounded-sm bg-primary px-1.5 py-0.5 font-mono uppercase text-primary-foreground"
                  >
                    {{ dl.format || 'FILE' }}
                  </span>
                  <span class="truncate text-xs font-medium text-foreground">
                    {{ dl.title || dl.format }}
                  </span>
                </div>
                <p class="mt-0.5 truncate font-mono text-[10px] text-muted-foreground">
                  {{ dl.media_type }}
                </p>
              </div>

              <Button
                variant="secondary"
                size="sm"
                :loading="Boolean(importingKeys[opdsImportKey(item.sourceId, dl.href)])"
                @click="emit('import', item.sourceId, item.entry, dl)"
              >
                <component
                  :is="importedKeys[opdsImportKey(item.sourceId, dl.href)] ? LuCheck : LuDownload"
                  v-if="!importingKeys[opdsImportKey(item.sourceId, dl.href)]"
                  class="size-3.5"
                />
                <span>
                {{
                  importingKeys[opdsImportKey(item.sourceId, dl.href)]
                    ? t('repository.importingBtn')
                    : importedKeys[opdsImportKey(item.sourceId, dl.href)]
                      ? t('repository.importedBtn')
                      : t('repository.importBtn')
                }}
              </span>
              </Button>
            </div>
          </div>
        </div>
      </div>
    </template>
  </div></SheetContent></Sheet>
</template>
