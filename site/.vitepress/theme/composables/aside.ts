/*
 * Replaces the default theme's `composables/aside` (wired up by a Vite alias
 * in config.mts).
 *
 * VitePress decides "is the right-hand aside on screen?" here, and the outline
 * only tracks the section you are reading while that is true. Upstream says
 * 1280px with a sidebar. custom.css shows the aside from 1100px, so between
 * 1100 and 1279px the outline was visible but never updated: whatever you
 * clicked or scrolled to, the first entry stayed red. Keep this breakpoint
 * equal to the one in custom.css ("right outline from 1100px").
 */
import { useMediaQuery } from '@vueuse/core'
import { computed } from 'vue'
import { useSidebar } from 'vitepress/theme'

export const ASIDE_WITH_SIDEBAR_MIN_WIDTH = 1100

export function useAside() {
  const { hasSidebar } = useSidebar()
  const is960 = useMediaQuery('(min-width: 960px)')
  const isWithSidebar = useMediaQuery(`(min-width: ${ASIDE_WITH_SIDEBAR_MIN_WIDTH}px)`)

  const isAsideEnabled = computed(() =>
    hasSidebar.value ? isWithSidebar.value : is960.value
  )

  return { isAsideEnabled }
}
