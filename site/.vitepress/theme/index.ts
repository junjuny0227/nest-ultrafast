// The default VitePress theme, restyled after docs.nestjs.com in custom.css:
// a floating header card, a sidebar card with uppercase section titles, red accents,
// dark code blocks with a filename bar, and HINT/NOTE/WARNING callouts.
import DefaultTheme from 'vitepress/theme'
import type { Theme } from 'vitepress'

// Self-hosted fonts (no request to Google Fonts at run time).
import '@fontsource/manrope/400.css'
import '@fontsource/manrope/500.css'
import '@fontsource/manrope/600.css'
import '@fontsource/manrope/700.css'
import '@fontsource/manrope/800.css'
import '@fontsource/inconsolata/400.css'
import '@fontsource/inconsolata/600.css'

import './custom.css'

export default {
  extends: DefaultTheme
} satisfies Theme
