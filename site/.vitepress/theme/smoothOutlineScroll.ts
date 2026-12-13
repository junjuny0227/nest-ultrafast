/*
 * Smooth scrolling for the right-hand "On this page" outline.
 *
 * VitePress's router handles every in-page hash click itself (a capture-phase
 * listener on window) and only animates clicks on a heading's own "#"
 * (.header-anchor); outline links jump. Its jump is `window.scrollTo(0, top)`
 * run on the next animation frame, and a plain scrollTo follows the CSS
 * `scroll-behavior` of the root element. So for an outline click we switch
 * that to `smooth` until the scroll ends, and leave everything else (page
 * changes, back/forward, initial hash) as instant as before.
 *
 * Our listener is registered after the router's, so it runs before that frame.
 */
const RESET_AFTER_MS = 1500

export function installSmoothOutlineScroll(): void {
  if (typeof window === 'undefined') return

  const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)')
  const root = document.documentElement
  let resetTimer: number | undefined

  function reset() {
    root.style.removeProperty('scroll-behavior')
    window.clearTimeout(resetTimer)
    window.removeEventListener('scrollend', reset)
  }

  window.addEventListener(
    'click',
    (e) => {
      if (reducedMotion.matches || !(e.target instanceof Element)) return
      if (!e.target.closest('.VPDocAsideOutline a.outline-link, .VPLocalNavOutlineDropdown a.outline-link')) return

      reset()
      root.style.scrollBehavior = 'smooth'
      window.addEventListener('scrollend', reset, { once: true })
      resetTimer = window.setTimeout(reset, RESET_AFTER_MS)
    },
    { capture: true }
  )
}
