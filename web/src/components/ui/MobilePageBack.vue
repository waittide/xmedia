<script setup lang="ts">
import { inject, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { DialogClose } from 'reka-ui'
import { LuArrowLeft } from 'vue-icons-plus/lu'
import { pageBackKey } from './useMobilePage'

const visible = inject(pageBackKey, ref(false))
const { t } = useI18n()
</script>

<template>
  <DialogClose
    v-if="visible"
    data-page-back
    class="absolute top-1.5 left-1.5 inline-flex size-11 cursor-pointer items-center justify-center rounded-full hover:bg-muted"
    :aria-label="t('common.back')"
  >
    <LuArrowLeft class="size-5" />
  </DialogClose>
</template>
