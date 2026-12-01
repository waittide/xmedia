import { readonly, ref } from 'vue'

const COMPACT_MEDIA_QUERY = '(max-width: 599.98px)'

const compactRef = ref(
  typeof window !== 'undefined' && typeof window.matchMedia === 'function'
    ? window.matchMedia(COMPACT_MEDIA_QUERY).matches
    : false,
)

let initialized = false

function ensureMediaListener(): void {
  if (initialized || typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return
  }
  initialized = true
  const mql = window.matchMedia(COMPACT_MEDIA_QUERY)
  compactRef.value = mql.matches
  const onChange = (ev: MediaQueryListEvent) => {
    compactRef.value = ev.matches
  }
  if (typeof mql.addEventListener === 'function') {
    mql.addEventListener('change', onChange)
  }
}

export function useCompactViewport() {
  ensureMediaListener()
  return readonly(compactRef)
}
