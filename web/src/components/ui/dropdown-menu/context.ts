import type { InjectionKey } from 'vue'

export interface DropdownMenuClickContext {
  markPointerDown: () => void
  toggleFromClick: () => void
}

export const DROPDOWN_MENU_CLICK_KEY: InjectionKey<DropdownMenuClickContext> = Symbol(
  'xmedia-dropdown-menu-click',
)
