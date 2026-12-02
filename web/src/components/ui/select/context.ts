import type { InjectionKey } from 'vue'

export interface SelectClickContext {
  markPointerDown: () => void
  toggleFromClick: () => void
}

export const SELECT_CLICK_KEY: InjectionKey<SelectClickContext> = Symbol('xmedia-select-click')
