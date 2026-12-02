<script setup lang="ts">
import {
  Button,
  FormField,
  SegmentedControl,
} from '@/components/ui'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuLock, LuUnlock } from 'vue-icons-plus/lu'
import {
  isVideoFieldLockedIn,
  toggleVideoFieldLockIn,
  type VideoInspectorForm,
} from './types'

const props = withDefaults(
  defineProps<{
    form: VideoInspectorForm
    hideLocks?: boolean
  }>(),
  {
    hideLocks: false,
  },
)

const { t } = useI18n()

const nfoKindModel = computed<'movie' | 'episode'>({
  get: () => (props.form.isEpisode ? 'episode' : 'movie'),
  set: (v) => {
    props.form.isEpisode = v === 'episode'
  },
})

const nfoKindOptions = computed(() => [
  { value: 'movie' as const, label: t('tool.forms.video.movieNfo') },
  { value: 'episode' as const, label: t('tool.forms.video.episodeNfo') },
])

function isVideoFieldLocked(field: string): boolean {
  return isVideoFieldLockedIn(props.form.lockedFields, field)
}

function toggleVideoFieldLock(field: string): void {
  props.form.lockedFields = toggleVideoFieldLockIn(props.form.lockedFields, field)
}
</script>

<template><div class="space-y-3">
    <SegmentedControl size="sm" v-model="nfoKindModel" :options="nfoKindOptions" /><div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
      <div class="sm:col-span-2">
        <FormField size="sm" v-model="form.title" :label="form.isEpisode ? t('tool.forms.video.episodeTitle') : t('tool.forms.video.movieTitle')"><template v-if="!hideLocks" #trailing>
            <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.video.movieTitle') })" @click="toggleVideoFieldLock('title')" class="-mr-2" :class="(isVideoFieldLocked('title')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isVideoFieldLocked('title') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
          </template></FormField>
      </div><div v-if="form.isEpisode" class="sm:col-span-2">
        <FormField size="sm" v-model="form.showTitle" :label="t('tool.forms.video.showTitle')"><template v-if="!hideLocks" #trailing>
            <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.video.showTitle') })" @click="toggleVideoFieldLock('show_title')" class="-mr-2" :class="(isVideoFieldLocked('show_title')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isVideoFieldLocked('show_title') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
          </template></FormField>
      </div><div class="sm:col-span-2">
        <FormField size="sm" v-model="form.originalTitle" :label="t('tool.forms.video.originalTitle')"><template v-if="!hideLocks" #trailing>
            <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.video.originalTitle') })" @click="toggleVideoFieldLock('original_title')" class="-mr-2" :class="(isVideoFieldLocked('original_title')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isVideoFieldLocked('original_title') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
          </template></FormField>
      </div><div v-if="form.isEpisode" class="grid grid-cols-2 gap-2.5 sm:col-span-2">
        <FormField size="sm" v-model="form.season" type="number" min="0" :label="t('tool.forms.video.season')" /><FormField size="sm" v-model="form.episode" type="number" min="0" :label="t('tool.forms.video.episode')" />
      </div><FormField size="sm" v-model="form.year" type="number" :label="t('tool.forms.video.year')"><template v-if="!hideLocks" #trailing>
          <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.video.year') })" @click="toggleVideoFieldLock('year')" class="-mr-2" :class="(isVideoFieldLocked('year')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isVideoFieldLocked('year') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
        </template></FormField><FormField size="sm" v-model="form.rating" type="number" step="0.1" :label="t('tool.forms.video.rating')"><template v-if="!hideLocks" #trailing>
          <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.video.rating') })" @click="toggleVideoFieldLock('rating')" class="-mr-2" :class="(isVideoFieldLocked('rating')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isVideoFieldLocked('rating') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
        </template></FormField><FormField size="sm" v-model="form.tmdbId" :label="t('tool.forms.video.tmdbId')" /><FormField size="sm" v-model="form.bangumiId" :label="t('tool.forms.video.bangumiId')" /><FormField size="sm" v-model="form.directors" :label="t('tool.forms.video.directors')"><template v-if="!hideLocks" #trailing>
          <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.video.directors') })" @click="toggleVideoFieldLock('directors')" class="-mr-2" :class="(isVideoFieldLocked('directors')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isVideoFieldLocked('directors') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
        </template></FormField><FormField size="sm" v-model="form.studio" :label="t('tool.forms.video.studio')"><template v-if="!hideLocks" #trailing>
          <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.video.studio') })" @click="toggleVideoFieldLock('studio')" class="-mr-2" :class="(isVideoFieldLocked('studio')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isVideoFieldLocked('studio') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
        </template></FormField><div class="sm:col-span-2">
        <FormField size="sm" v-model="form.actors" :label="t('tool.forms.video.actors')"><template v-if="!hideLocks" #trailing>
            <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.video.actors') })" @click="toggleVideoFieldLock('actors')" class="-mr-2" :class="(isVideoFieldLocked('actors')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isVideoFieldLocked('actors') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
          </template></FormField>
      </div><FormField size="sm" v-model="form.genres" :label="t('tool.forms.video.genres')"><template v-if="!hideLocks" #trailing>
          <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.video.genres') })" @click="toggleVideoFieldLock('genres')" class="-mr-2" :class="(isVideoFieldLocked('genres')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isVideoFieldLocked('genres') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
        </template></FormField><FormField size="sm" v-model="form.tags" :label="t('tool.forms.video.tags')"><template v-if="!hideLocks" #trailing>
          <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.video.tags') })" @click="toggleVideoFieldLock('tags')" class="-mr-2" :class="(isVideoFieldLocked('tags')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isVideoFieldLocked('tags') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
        </template></FormField><div class="sm:col-span-2">
        <FormField v-model="form.summary" multiline :rows="5" :label="t('tool.forms.video.plot')"><template v-if="!hideLocks" #trailing>
            <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.video.plot') })" @click="toggleVideoFieldLock('summary')" class="-mr-2" :class="(isVideoFieldLocked('summary')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isVideoFieldLocked('summary') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
          </template></FormField>
      </div>
    </div>
  </div></template>
