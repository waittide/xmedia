<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { LuArrowLeft, LuChevronRight, LuTrash2, LuUserPlus } from 'vue-icons-plus/lu'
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

const route = useRoute()
const router = useRouter()
const users = ref<UserDto[]>([])
const userId = computed(() => route.params.userId)
const selected = computed(() => users.value.find(user => user.id === userId.value))

function showList(): void {
  if (window.history.state?.back === '/settings/users') router.back()
  else void router.replace('/settings/users')
}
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
    if (userId.value && userId.value !== 'new' && !selected.value) showList()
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
    showList()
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
    showList()
  } catch (err) {
    emit('error', err instanceof Error ? err.message : String(err))
  }
}
</script>

<template>
  <div v-if="userId" class="space-y-4">
    <Button class="hidden md:inline-flex" variant="ghost" @click="showList">
      <LuArrowLeft />{{ t('admin.usersListTitle') }}
    </Button>
    <form v-if="userId === 'new'" class="mx-auto max-w-xl space-y-4" @submit.prevent="handleCreateUser">
      <h2 class="hidden font-semibold md:block">{{ t('admin.createUserTitle') }}</h2>
      <FormField v-model="newUsername" required :label="t('auth.username')" :placeholder="t('auth.usernamePlaceholder')" :disabled="creatingUser" />
      <FormField v-model="newDisplayName" :label="t('auth.displayName')" :placeholder="t('auth.displayNamePlaceholder')" :disabled="creatingUser" />
      <FormField v-model="newPassword" type="password" required autocomplete="new-password" :label="t('auth.password')" :placeholder="t('auth.passwordPlaceholder')" :disabled="creatingUser" />
      <label class="block space-y-2 text-sm">
        <span>{{ t('admin.userRoleLabel') }}</span>
        <SimpleSelect :model-value="newRole" @change="newRole = $event as UserRole" :options="roleOptions" :disabled="creatingUser" />
      </label>
      <div class="sticky bottom-0 bg-background py-2">
        <Button type="submit" class="h-11 w-full" :loading="creatingUser">{{ t('admin.createUserBtn') }}</Button>
      </div>
    </form>
    <template v-else-if="selected">
      <Card class="space-y-4 p-4">
        <div>
          <h2 class="font-semibold">{{ selected.display_name || selected.username }}</h2>
          <p class="text-xs text-muted-foreground">@{{ selected.username }}</p>
        </div>
        <label class="flex items-center justify-between gap-3 text-sm">
          {{ t('admin.userRoleLabel') }}
          <SimpleSelect class="w-40 max-w-[58%]" :model-value="selected.role" :options="roleOptions" :disabled="selected.id === authStore.user?.id" @change="handleRoleChange(selected, $event)" />
        </label>
        <label class="flex min-h-10 items-center justify-between gap-2 text-sm">
          {{ selected.is_active ? t('auth.activeAccount') : t('auth.disabledAccount') }}
          <Switch :model-value="selected.is_active" :disabled="selected.id === authStore.user?.id" @update:model-value="handleActiveToggle(selected, $event)" />
        </label>
      </Card>
      <form class="space-y-3 rounded-lg border p-4" @submit.prevent="handleResetUserPassword(selected)">
        <FormField v-model="resetPwdMap[selected.id]" type="password" autocomplete="new-password" :label="t('admin.resetPasswordTitle')" :placeholder="t('admin.resetPasswordPlaceholder')" />
        <Button variant="outline" type="submit" :disabled="(resetPwdMap[selected.id]?.length ?? 0) < 6">{{ t('admin.resetPasswordBtn') }}</Button>
      </form>
      <Button v-if="selected.id !== authStore.user?.id" variant="ghost" class="text-destructive hover:text-destructive" @click="handleDeleteUser(selected)">
        <LuTrash2 />{{ t('admin.deleteUser') }}
      </Button>
    </template>
  </div>
  <div v-else class="space-y-3">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <span class="text-sm text-muted-foreground">{{ t('admin.usersListTitle') }} · {{ users.length }}</span>
      <div class="flex items-center gap-2">
        <RefreshButton :action="loadUsers" />
        <Button to="/settings/users/new"><LuUserPlus />{{ t('admin.createUserBtn') }}</Button>
      </div>
    </div>
    <ul class="divide-y rounded-xl border bg-card">
      <li v-for="user in users" :key="user.id">
        <RouterLink :to="{ name: 'settings-user', params: { userId: user.id } }" class="flex items-center gap-3 px-4 py-3 hover:bg-muted/50">
          <div class="min-w-0 flex-1">
            <p class="text-sm font-medium">{{ user.display_name || user.username }}</p>
            <p class="truncate text-xs text-muted-foreground">@{{ user.username }}</p>
          </div>
          <span class="max-w-[45%] text-right text-xs text-muted-foreground">
            {{ user.role === 'admin' ? t('auth.roleAdmin') : t('auth.roleMember') }}
            <span v-if="!user.is_active" class="block text-destructive">{{ t('auth.disabledAccount') }}</span>
          </span>
          <LuChevronRight class="size-4 shrink-0 text-muted-foreground" />
        </RouterLink>
      </li>
    </ul>
  </div>
</template>
