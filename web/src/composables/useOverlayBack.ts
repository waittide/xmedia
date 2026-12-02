import type { WatchSource } from 'vue'
import { useEscapeStack } from '@/composables/useEscapeStack'

/**
 * Registers an open overlay (Dialog / Sheet / Drawer / Lightbox) on the global
 * Escape & mobile Back stack so hardware Back and Escape dismiss the topmost layer.
 */
export function useOverlayBack(
  openSource: WatchSource<boolean>,
  onDismiss: () => void,
): void {
  const { register } = useEscapeStack()
  register(openSource, onDismiss)
}
