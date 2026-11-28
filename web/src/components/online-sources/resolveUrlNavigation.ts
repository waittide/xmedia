import type { Router } from 'vue-router'
import { itemRoute, playRoute } from '@/sources'
import type { PluginResolvedUrlDto } from './types'

export async function navigateToResolvedPluginUrl(
  router: Router,
  resolved: PluginResolvedUrlDto,
): Promise<boolean> {
  const domain = resolved.domain
  const sourceId = resolved.source_id
  const title = resolved.title ?? undefined
  const subtitle = resolved.subtitle ?? undefined
  const cover = resolved.cover_url ?? undefined

  if (domain === 'book') {
    const bookUrl = resolved.item_url || resolved.toc_url || ''
    if (!bookUrl) return false
    const query: Record<string, string> = {
      source: sourceId,
      ref: bookUrl,
    }
    if (resolved.toc_url) query.toc = resolved.toc_url
    if (resolved.chapter_url) query.chapterUrl = resolved.chapter_url
    if (title) query.title = title
    if (subtitle) query.author = subtitle
    if (cover) query.cover = cover
    await router.push({ path: '/book/play/online', query })
    return true
  }

  if (domain === 'comic') {
    const comicUrl = resolved.item_url || resolved.toc_url || ''
    if (resolved.kind === 'chapter' && resolved.chapter_url) {
      await router.push(
        playRoute({
          scope: 'online',
          domain: 'comic',
          sourceId,
          ref: comicUrl || resolved.chapter_url,
          hints: {
            title,
            author: subtitle,
            cover,
            extra: {
              chapter: resolved.chapter_url,
              ...(resolved.toc_url ? { toc: resolved.toc_url } : {}),
            },
          },
        }),
      )
      return true
    }
    if (!comicUrl) return false
    await router.push(
      itemRoute({
        scope: 'online',
        domain: 'comic',
        sourceId,
        ref: comicUrl,
        hints: {
          title,
          author: subtitle,
          cover,
          extra: resolved.toc_url ? { toc: resolved.toc_url } : undefined,
        },
      }),
    )
    return true
  }

  if (domain === 'video') {
    const detailRef = resolved.item_url || resolved.item_id || ''
    if (resolved.kind === 'episode' && resolved.play_url) {
      await router.push(
        playRoute({
          scope: 'online',
          domain: 'video',
          sourceId,
          ref: detailRef || resolved.play_url,
          hints: {
            title,
            cover,
            extra: {
              play: resolved.play_url,
              ...(resolved.item_id ? { vid: resolved.item_id } : {}),
            },
          },
        }),
      )
      return true
    }
    if (!detailRef) return false
    await router.push(
      itemRoute({
        scope: 'online',
        domain: 'video',
        sourceId,
        ref: detailRef,
        hints: {
          title,
          cover,
          extra: resolved.item_id ? { vid: resolved.item_id } : undefined,
        },
      }),
    )
    return true
  }

  if (domain === 'music') {
    const trackRef = resolved.item_id || resolved.item_url || ''
    if (!trackRef) return false
    await router.push(
      itemRoute({
        scope: 'online',
        domain: 'music',
        sourceId,
        ref: trackRef,
        hints: { title, author: subtitle, cover },
      }),
    )
    return true
  }

  return false
}
