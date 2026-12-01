<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { LuBookOpen, LuCheck, LuCloud, LuDownload } from 'vue-icons-plus/lu'
import type { OpdsDownloadLinkDto, OpdsEntryDto } from '@/api/appHost'
import { MdButton, MdSheet } from '@/components/ui'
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
  <MdSheet
    :open="item !== null"
    :title="item?.entry.title || t('remote.opdsDetailTitle')"
    :subtitle="item?.entry.authors.join(', ') || t('remote.opdsUnknownAuthor')"
    size="md"
    @close="emit('close')"
  >
    <template v-if="item">
      <div class="space-y-5">
        <!-- Top Hero: Fixed 2:3 Cover (self-start prevents flex stretching) + Meta & Primary Action -->
        <div class="flex items-start gap-4">
          <div
            class="book-shadow relative aspect-[2/3] w-24 shrink-0 self-start overflow-hidden rounded-corner-md bg-surface-container sm:w-28"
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
              class="flex h-full w-full items-center justify-center text-on-surface-variant/50"
            >
              <LuBookOpen class="h-8 w-8" />
            </div>
          </div>

          <div class="flex min-w-0 flex-1 flex-col gap-2.5">
            <div class="flex flex-wrap items-center gap-1.5">
              <span
                class="text-label-small inline-flex items-center gap-1 rounded-corner-full bg-surface-container-high px-2.5 py-0.5 text-on-surface-variant"
              >
                <LuCloud class="h-3 w-3 shrink-0" aria-hidden="true" />
                <span class="truncate">{{ item.sourceName }}</span>
              </span>
              <span
                v-if="item.entry.updated"
                class="text-label-small rounded-corner-full bg-surface-container px-2.5 py-0.5 text-on-surface-variant"
              >
                {{ formatOpdsUpdatedDate(item.entry.updated, String(locale)) }}
              </span>
            </div>

            <!-- Quick Primary Import Button when at least one format exists -->
            <div v-if="item.entry.downloads[0]" class="flex flex-wrap items-center gap-2 pt-1">
              <MdButton
                variant="filled"
                size="sm"
                :icon="
                  importedKeys[opdsImportKey(item.sourceId, item.entry.downloads[0].href)]
                    ? LuCheck
                    : LuDownload
                "
                :disabled="
                  Boolean(
                    importingKeys[opdsImportKey(item.sourceId, item.entry.downloads[0].href)],
                  )
                "
                @click="emit('import', item.sourceId, item.entry, item.entry.downloads[0])"
              >
                {{
                  importingKeys[opdsImportKey(item.sourceId, item.entry.downloads[0].href)]
                    ? t('remote.importingBtn')
                    : importedKeys[opdsImportKey(item.sourceId, item.entry.downloads[0].href)]
                      ? t('remote.importedBtn')
                      : `${t('remote.importBtn')} (${(item.entry.downloads[0].format || 'FILE').toUpperCase()})`
                }}
              </MdButton>
            </div>
          </div>
        </div>

        <!-- Summary Block (full width below cover for comfortable reading) -->
        <div
          v-if="item.entry.summary"
          class="rounded-corner-lg bg-surface-container-low px-4 py-3"
        >
          <p class="text-body-small whitespace-pre-line leading-relaxed text-on-surface-variant">
            {{ item.entry.summary }}
          </p>
        </div>

        <!-- Available Formats List -->
        <div class="space-y-2">
          <h4 class="text-label-medium text-on-surface-variant">
            {{ t('remote.opdsFormats') }}
          </h4>
          <div
            v-if="item.entry.downloads.length === 0"
            class="text-body-small rounded-corner-lg bg-surface-container p-4 text-center text-on-surface-variant"
          >
            {{ t('remote.opdsNoDownload') }}
          </div>
          <div v-else class="space-y-2">
            <div
              v-for="dl in item.entry.downloads"
              :key="dl.href"
              class="flex items-center justify-between gap-3 rounded-corner-lg bg-surface-container px-3.5 py-2.5"
            >
              <div class="min-w-0">
                <div class="flex items-center gap-2">
                  <span
                    class="text-label-small rounded-corner-xs bg-primary-container px-1.5 py-0.5 font-mono uppercase text-on-primary-container"
                  >
                    {{ dl.format || 'FILE' }}
                  </span>
                  <span class="truncate text-xs font-medium text-on-surface">
                    {{ dl.title || dl.format }}
                  </span>
                </div>
                <p class="mt-0.5 truncate font-mono text-[10px] text-on-surface-variant">
                  {{ dl.media_type }}
                </p>
              </div>

              <MdButton
                variant="tonal"
                size="sm"
                :icon="
                  importedKeys[opdsImportKey(item.sourceId, dl.href)] ? LuCheck : LuDownload
                "
                :disabled="Boolean(importingKeys[opdsImportKey(item.sourceId, dl.href)])"
                @click="emit('import', item.sourceId, item.entry, dl)"
              >
                {{
                  importingKeys[opdsImportKey(item.sourceId, dl.href)]
                    ? t('remote.importingBtn')
                    : importedKeys[opdsImportKey(item.sourceId, dl.href)]
                      ? t('remote.importedBtn')
                      : t('remote.importBtn')
                }}
              </MdButton>
            </div>
          </div>
        </div>
      </div>
    </template>
  </MdSheet>
</template>
