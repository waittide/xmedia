<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuTrash2, LuUserPlus } from 'vue-icons-plus/lu'
import { api } from '@/api/client'
import {
  Button,
  Card,
  FormField,
  RefreshButton,
  SimpleSelect,
  Switch,
} from '@/components/ui'
import { useAuthStore } from '@/stores/auth'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import type { UserDto, UserRole } from '@/types/api'

const emit = defineEmits<{
  error: [message: string]
}>()

const { t } = useI18n()
const authStore = useAuthStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()

const users = ref<UserDto[]>([])
const newUsername = ref('')
const newDisplayName = ref('')
const newPassword = ref('')
const newRole = ref<UserRole>('member')
const creatingUser = ref(false)
const resetPwdMap = ref<Record<string, string>>({})

const roleOptions = computed(() => [
  { value: 'member', label: t('auth.roleMember') },
  { value: 'admin', label: t('auth.roleAdmin') },
])

async function loadUsers(): Promise<void> {
  users.value = await api.listUsers()
}

onMounted(async () => {
  try {
    await loadUsers()
  } catch (err) {
    emit('error', err instanceof Error ? err.message : String(err))
  }
})

async function handleCreateUser(): Promise<void> {
  emit('error', '')
  const trimmedUsername = newUsername.value.trim()
  if (trimmedUsername.length < 2) {
    emit('error', t('auth.usernamePlaceholder'))
    return
  }
  if (newPassword.value.length < 6) {
    emit('error', t('auth.passwordPlaceholder'))
    return
  }
  creatingUser.value = true
  try {
    await api.createUser({
      username: trimmedUsername,
      display_name: newDisplayName.value.trim() || undefined,
      password: newPassword.value,
      role: newRole.value,
    })
    newUsername.value = ''
    newDisplayName.value = ''
    newPassword.value = ''
    newRole.value = 'member'
    await loadUsers()
  } catch (err) {
    emit('error', err instanceof Error ? err.message : String(err))
  } finally {
    creatingUser.value = false
  }
}

async function handleRoleChange(u: UserDto, role: string): Promise<void> {
  emit('error', '')
  try {
    await api.updateUser(u.id, { role: role as UserRole })
    await loadUsers()
  } catch (err) {
    emit('error', err instanceof Error ? err.message : String(err))
  }
}

async function handleActiveToggle(u: UserDto, nextActive: boolean): Promise<void> {
  emit('error', '')
  try {
    await api.updateUser(u.id, { is_active: nextActive })
    await loadUsers()
  } catch (err) {
    emit('error', err instanceof Error ? err.message : String(err))
  }
}

async function handleResetUserPassword(u: UserDto): Promise<void> {
  const pwd = resetPwdMap.value[u.id] ?? ''
  if (pwd.length < 6) return
  const confirmed = await dialogStore.confirm({
    title: t('admin.resetPasswordTitle'),
    message: t('admin.confirmResetPassword', { username: u.username }),
    confirmText: t('admin.resetPasswordBtn'),
    danger: true,
  })
  if (!confirmed) return
  emit('error', '')
  try {
    await api.updateUser(u.id, { password: pwd })
    resetPwdMap.value[u.id] = ''
    snackbarStore.show(t('admin.passwordResetSuccess', { username: u.username }))
  } catch (err) {
    emit('error', err instanceof Error ? err.message : String(err))
  }
}

async function handleDeleteUser(u: UserDto): Promise<void> {
  const confirmed = await dialogStore.confirm({
    title: t('admin.deleteUser'),
    message: t('admin.confirmDeleteUser', { username: u.username }),
    danger: true,
  })
  if (!confirmed) return
  emit('error', '')
  try {
    await api.deleteUser(u.id)
    await loadUsers()
  } catch (err) {
    emit('error', err instanceof Error ? err.message : String(err))
  }
}
</script>

<template><!-- Create New User --><Card class="p-6 space-y-4"><div>
      <h2 class="text-base font-semibold text-foreground">
        {{ t('admin.createUserTitle') }}
      </h2><p class="text-xs mt-1 text-muted-foreground">
        {{ t('admin.createUserDesc') }}
      </p>
    </div><form class="space-y-4" @submit.prevent="handleCreateUser">
      <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
        <FormField size="sm" v-model="newUsername" required :label="t('auth.username')" :placeholder="t('auth.usernamePlaceholder')" :disabled="creatingUser" /><FormField size="sm" v-model="newDisplayName" :label="t('auth.displayName')" :placeholder="t('auth.displayNamePlaceholder')" :disabled="creatingUser" /><FormField size="sm" v-model="newPassword" type="password" required autocomplete="new-password" :label="t('auth.password')" :placeholder="t('auth.passwordPlaceholder')" :disabled="creatingUser" /><div>
          <label class="text-xs font-medium mb-1 block text-muted-foreground">
            {{ t('admin.userRoleLabel') }}
          </label><SimpleSelect size="sm" :model-value="newRole" :options="roleOptions" :disabled="creatingUser" @update:model-value="newRole = $event as UserRole" />
        </div>
      </div><Button type="submit" :loading="creatingUser"><component :is="LuUserPlus" v-if="!(creatingUser)" class="size-4 shrink-0" aria-hidden="true" />{{ t('admin.createUserBtn') }}</Button>
    </form></Card><!-- System Users List --><Card class="p-0 overflow-hidden"><div class="flex items-center justify-between gap-3 px-4 pt-4 pb-2 sm:px-5">
      <div class="flex items-center gap-2">
        <h2 class="text-base font-semibold text-foreground">
          {{ t('admin.usersListTitle') }}
        </h2><span
          class="text-[11px] font-medium rounded-full bg-muted px-2.5 py-0.5 tabular-nums text-muted-foreground"
        >
          {{ users.length }}
        </span>
      </div><RefreshButton :action="loadUsers" />
    </div><ul class="divide-y divide-border/6">
      <li
        v-for="u in users"
        :key="u.id"
        class="flex flex-col justify-between gap-3 px-4 py-3.5 sm:px-5 sm:py-4 lg:flex-row lg:items-center"
      >
        <div class="min-w-0">
          <div class="flex flex-wrap items-center gap-2">
            <span class="text-sm font-medium truncate text-foreground">
              {{ u.display_name || u.username }}
            </span><span class="text-xs font-mono text-muted-foreground">
              @{{ u.username }}
            </span>
          </div>
        </div><div class="flex flex-wrap items-center gap-2.5 sm:gap-3">
          <div class="w-32">
            <SimpleSelect size="sm" :model-value="u.role" :options="roleOptions" :disabled="u.id === authStore.user?.id" @update:model-value="handleRoleChange(u, $event)" />
          </div><label class="inline-flex cursor-pointer items-center gap-2.5 text-sm font-medium text-foreground"><Switch :model-value="u.is_active" :disabled="u.id === authStore.user?.id" @update:model-value="handleActiveToggle(u, $event)" /><span>{{ u.is_active ? t('auth.activeAccount') : t('auth.disabledAccount') }}</span></label><form
            class="flex min-w-0 flex-1 items-center gap-1.5 sm:flex-initial"
            @submit.prevent="handleResetUserPassword(u)"
          >
            <div class="min-w-0 flex-1 sm:w-40">
              <FormField size="sm" v-model="resetPwdMap[u.id]" type="password" autocomplete="new-password" :placeholder="t('admin.resetPasswordPlaceholder')" :aria-label="t('admin.resetPasswordPlaceholder')" />
            </div><Button variant="outline" type="submit" :disabled="(resetPwdMap[u.id]?.length ?? 0) < 6" class="shrink-0">{{ t('admin.resetPasswordBtn') }}</Button>
          </form><Button variant="ghost" size="icon-sm" :title="t('admin.deleteUser')" v-if="u.id !== authStore.user?.id" :aria-label="t('admin.deleteUser')" @click="handleDeleteUser(u)" class="hover:text-destructive"><component :is="LuTrash2" class="size-4" aria-hidden="true" /></Button>
        </div>
      </li>
    </ul></Card></template>
