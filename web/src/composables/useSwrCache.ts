/**
 * Lightweight in-memory Stale-While-Revalidate (SWR) cache for instant,
 * flicker-free route and domain switching.
 *
 * Views hydrate synchronously from cached data on mount/route change,
 * then fetch fresh data in the background and update seamlessly.
 */

interface CacheEntry<T> {
  data: T
  updatedAt: number
}

const MAX_ENTRIES = 240
const store = new Map<string, CacheEntry<unknown>>()

export function getSwr<T>(key: string): T | undefined {
  const entry = store.get(key)
  if (!entry) return undefined
  // Refresh LRU order on read
  store.delete(key)
  store.set(key, entry)
  return entry.data as T
}

export function setSwr<T>(key: string, data: T): void {
  if (store.has(key)) {
    store.delete(key)
  } else if (store.size >= MAX_ENTRIES) {
    const oldestKey = store.keys().next().value
    if (oldestKey !== undefined) {
      store.delete(oldestKey)
    }
  }
  store.set(key, { data, updatedAt: Date.now() })
}

export function invalidateSwr(prefix: string): void {
  for (const key of Array.from(store.keys())) {
    if (key.startsWith(prefix)) {
      store.delete(key)
    }
  }
}

export function clearAllSwr(): void {
  store.clear()
}
