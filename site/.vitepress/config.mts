import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import type { Plugin } from 'vite'
import { defineConfig, type DefaultTheme } from 'vitepress'

const REPO = 'https://github.com/junjuny0227/nest-ultrafast'

type Locale = 'root' | 'ko'

// Page order is shared by every locale; only labels change.
const PAGES = {
  intro: '',
  start: 'getting-started',
  deploy: 'deployment',
  controllers: 'overview/controllers',
  providers: 'overview/providers',
  modules: 'overview/modules',
  pipes: 'overview/pipes',
  guards: 'overview/guards',
  interceptors: 'overview/interceptors',
  filters: 'overview/exception-filters',
  how: 'how-it-works',
  packages: 'packages',
  verification: 'verification',
  bench: 'benchmarks',
  features: 'features',
  diagnostics: 'diagnostics',
  compat: 'compatibility',
  roadmap: 'roadmap',
  contrib: 'contributing'
} as const

type Page = keyof typeof PAGES

interface Strings {
  label: string
  lang: string
  description: string
  groups: { intro: string; overview: string; internals: string; reference: string; project: string }
  pages: Record<Page, string>
  nav: { how: string; diagnostics: string; packages: string; start: string }
  isNew: string
  outline: string
  prev: string
  next: string
  edit: string
  lastUpdated: string
  langMenu: string
  returnToTop: string
  sidebarMenu: string
  darkMode: string
  lightMode: string
  darkModeSwitch: string
  notFound: { title: string; quote: string; link: string }
  search: any
}

const S: Record<Locale, Strings> = {
  root: {
    label: 'English',
    lang: 'en-US',
    description:
      'nest-ultrafast builds an unchanged NestJS application as a native Rust executable that answers HTTP requests like the Node.js app.',
    groups: {
      intro: 'Introduction',
      overview: 'Overview',
      internals: 'Under the hood',
      reference: 'Reference',
      project: 'Project'
    },
    pages: {
      intro: 'Introduction',
      start: 'Getting started',
      deploy: 'Check, targets and Docker',
      controllers: 'Controllers',
      providers: 'Providers',
      modules: 'Modules',
      pipes: 'Pipes',
      guards: 'Guards',
      interceptors: 'Interceptors',
      filters: 'Exception filters',
      how: 'How it works',
      packages: 'Packages',
      verification: 'Verification',
      bench: 'Benchmarks',
      features: 'Supported features',
      diagnostics: 'Diagnostics',
      compat: 'Known differences',
      roadmap: 'Roadmap',
      contrib: 'Contributing'
    },
    nav: { how: 'How it works', diagnostics: 'Diagnostics', packages: 'Packages', start: 'Get started' },
    isNew: 'New',
    outline: 'On this page',
    prev: 'Previous',
    next: 'Next',
    edit: 'Edit this page on GitHub',
    lastUpdated: 'Last updated',
    langMenu: 'Change language',
    returnToTop: 'Return to top',
    sidebarMenu: 'Menu',
    darkMode: 'Switch to dark theme',
    lightMode: 'Switch to light theme',
    darkModeSwitch: 'Appearance',
    notFound: {
      title: 'Page not found',
      quote: 'This page does not exist in the nest-ultrafast documentation.',
      link: 'Go to the introduction'
    },
    search: {
      button: { buttonText: 'Search', buttonAriaLabel: 'Search' },
      modal: {
        displayDetails: 'Display detailed list',
        resetButtonTitle: 'Reset search',
        backButtonTitle: 'Close search',
        noResultsText: 'No results for',
        footer: { selectText: 'to select', navigateText: 'to navigate', closeText: 'to close' }
      }
    }
  },
  ko: {
    label: '한국어',
    lang: 'ko-KR',
    description:
      'nest-ultrafast는 코드를 바꾸지 않은 NestJS 애플리케이션을, Node.js 앱과 똑같이 HTTP 요청에 응답하는 네이티브 Rust 실행 파일로 빌드합니다.',
    groups: {
      intro: '소개',
      overview: '개요',
      internals: '내부 구조',
      reference: '레퍼런스',
      project: '프로젝트'
    },
    pages: {
      intro: '소개',
      start: '시작하기',
      deploy: '검사, 타깃, Docker',
      controllers: '컨트롤러',
      providers: '프로바이더',
      modules: '모듈',
      pipes: '파이프',
      guards: '가드',
      interceptors: '인터셉터',
      filters: '예외 필터',
      how: '동작 원리',
      packages: '패키지',
      verification: '검증',
      bench: '벤치마크',
      features: '지원 기능',
      diagnostics: '진단 코드',
      compat: '알려진 차이',
      roadmap: '로드맵',
      contrib: '기여하기'
    },
    nav: { how: '동작 원리', diagnostics: '진단 코드', packages: '패키지', start: '시작하기' },
    isNew: 'New',
    outline: '이 페이지의 내용',
    prev: '이전',
    next: '다음',
    edit: 'GitHub에서 이 페이지 편집',
    lastUpdated: '마지막 수정',
    langMenu: '언어 변경',
    returnToTop: '맨 위로',
    sidebarMenu: '메뉴',
    darkMode: '어두운 테마로 전환',
    lightMode: '밝은 테마로 전환',
    darkModeSwitch: '화면 모드',
    notFound: {
      title: '페이지를 찾을 수 없습니다',
      quote: 'nest-ultrafast 문서에 없는 페이지입니다.',
      link: '소개로 이동'
    },
    search: {
      button: { buttonText: '검색', buttonAriaLabel: '검색' },
      modal: {
        displayDetails: '자세히 보기',
        resetButtonTitle: '검색어 지우기',
        backButtonTitle: '검색 닫기',
        noResultsText: '검색 결과가 없습니다',
        footer: { selectText: '선택', navigateText: '이동', closeText: '닫기' }
      }
    }
  }
}

function prefix(locale: Locale) {
  return locale === 'root' ? '/' : `/${locale}/`
}

function link(locale: Locale, page: Page) {
  return prefix(locale) + PAGES[page]
}

// The newest area of the docs carries a small red NEW badge, as on docs.nestjs.com.
const NEW_PAGES: Page[] = ['features', 'packages', 'deploy']

function badged(locale: Locale, text: string, page: Page) {
  return NEW_PAGES.includes(page) ? `<span class="nu-new">${S[locale].isNew}</span>${text}` : text
}

function sidebar(locale: Locale): DefaultTheme.SidebarItem[] {
  const s = S[locale]
  const item = (p: Page) => ({ text: badged(locale, s.pages[p], p), link: link(locale, p) })
  // Introduction is a single top-level link drawn like a group title (the empty items list
  // keeps VitePress from folding it into an untitled group). Every group starts collapsed;
  // VitePress opens the one that holds the current page.
  return [
    { text: s.groups.intro, link: link(locale, 'intro'), items: [] },
    {
      text: s.groups.overview,
      collapsed: true,
      items: [
        item('start'),
        item('deploy'),
        item('controllers'),
        item('providers'),
        item('modules'),
        item('pipes'),
        item('guards'),
        item('interceptors'),
        item('filters')
      ]
    },
    { text: s.groups.internals, collapsed: true, items: [item('how'), item('packages'), item('verification'), item('bench')] },
    { text: s.groups.reference, collapsed: true, items: [item('features'), item('diagnostics'), item('compat')] },
    { text: s.groups.project, collapsed: true, items: [item('roadmap'), item('contrib')] }
  ]
}

function themeConfig(locale: Locale): DefaultTheme.Config {
  const s = S[locale]
  return {
    nav: [
      { text: s.nav.how, link: link(locale, 'how'), activeMatch: `${prefix(locale)}(how-it-works|verification|benchmarks)` },
      { text: s.nav.diagnostics, link: link(locale, 'diagnostics') },
      { text: badged(locale, s.nav.packages, 'packages'), link: link(locale, 'packages') },
      // The last nav item is drawn as the red pill button (custom.css).
      { text: s.nav.start, link: link(locale, 'start') }
    ],
    sidebar: { [prefix(locale)]: sidebar(locale) },
    // The page title is the first outline entry, as on docs.nestjs.com.
    outline: { level: [1, 3], label: s.outline },
    docFooter: { prev: s.prev, next: s.next },
    editLink: {
      pattern: `${REPO}/edit/main/site/src/:path`,
      text: s.edit
    },
    lastUpdated: { text: s.lastUpdated },
    langMenuLabel: s.langMenu,
    returnToTopLabel: s.returnToTop,
    sidebarMenuLabel: s.sidebarMenu,
    darkModeSwitchLabel: s.darkModeSwitch,
    darkModeSwitchTitle: s.darkMode,
    lightModeSwitchTitle: s.lightMode,
    notFound: {
      title: s.notFound.title,
      quote: s.notFound.quote,
      linkLabel: s.notFound.link,
      linkText: s.notFound.link,
      code: '404'
    }
  }
}

const locales = Object.fromEntries(
  (Object.keys(S) as Locale[]).map((l) => [
    l,
    {
      label: S[l].label,
      lang: S[l].lang,
      link: prefix(l),
      description: S[l].description,
      themeConfig: themeConfig(l)
    }
  ])
)

// The "Copy markdown" button fetches each page's source: the build writes every page's .md
// next to its .html, and the dev server answers the same URLs from srcDir.
const SRC_DIR = fileURLToPath(new URL('../src', import.meta.url))

function rawMarkdownInDev(base: string): Plugin {
  return {
    name: 'nu-raw-markdown',
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const url = decodeURIComponent((req.url ?? '').split('?')[0])
        if (!url.startsWith(base) || !url.endsWith('.md')) return next()
        const file = path.join(SRC_DIR, url.slice(base.length))
        if (!file.startsWith(SRC_DIR) || !fs.existsSync(file)) return next()
        res.setHeader('Content-Type', 'text/markdown; charset=utf-8')
        res.end(fs.readFileSync(file))
      })
    }
  }
}

const escapeHtml = (s: string) =>
  s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')

export default defineConfig({
  title: 'nest-ultrafast',
  base: '/nest-ultrafast/',
  srcDir: 'src',
  cleanUrls: false,
  lastUpdated: true,
  appearance: 'dark',
  buildEnd(site) {
    for (const page of site.pages) {
      const out = path.join(site.outDir, page)
      fs.mkdirSync(path.dirname(out), { recursive: true })
      fs.copyFileSync(path.join(site.srcDir, page), out)
    }
  },
  vite: {
    plugins: [rawMarkdownInDev('/nest-ultrafast/')],
    resolve: {
      // Our useAside() turns outline tracking on at the same 1100px the CSS
      // shows the outline (see theme/composables/aside.ts).
      alias: [
        {
          // outline.js imports it as './aside', VPCarbonAds.vue as '../composables/aside'.
          find: /^(\.\/|.*\/composables\/)aside(\.js)?$/,
          replacement: fileURLToPath(new URL('./theme/composables/aside.ts', import.meta.url))
        }
      ]
    }
  },
  head: [
    ['link', { rel: 'icon', type: 'image/svg+xml', href: '/nest-ultrafast/logo.svg' }],
    ['meta', { name: 'theme-color', content: '#e0234e' }]
  ],
  sitemap: { hostname: 'https://junjuny0227.github.io/nest-ultrafast/' },
  markdown: {
    // Code blocks stay dark in both appearances, as on docs.nestjs.com.
    theme: 'dark-plus',
    container: {
      tipLabel: 'Hint',
      infoLabel: 'Note',
      warningLabel: 'Warning',
      dangerLabel: 'Danger',
      detailsLabel: 'Details'
    },
    config(md) {
      // ```ts [src/cats.controller.ts] renders a filename bar above the block.
      const fence = md.renderer.rules.fence!
      md.renderer.rules.fence = (tokens, idx, options, env, self) => {
        const m = tokens[idx].info.match(/\[([^\]]+)\]/)
        const html = fence(tokens, idx, options, env, self)
        if (!m) return html
        return html.replace(
          /^<div class="([^"]*)">/,
          (_, cls) => `<div class="${cls} nu-titled"><div class="nu-code-title">${escapeHtml(m[1])}</div>`
        )
      }
    }
  },
  locales,
  themeConfig: {
    logo: { light: '/logo.svg', dark: '/logo-dark.svg', alt: 'nest-ultrafast' },
    siteTitle: 'nest-ultrafast',
    socialLinks: [{ icon: 'github', link: REPO }],
    search: {
      provider: 'local',
      options: {
        miniSearch: {
          options: {
            // Korean text is indexed as characters and bigrams as well as words, so a
            // search for part of a compound word still finds it. Keep this function
            // self-contained: VitePress serializes it into the client bundle.
            tokenize: (text: string) => {
              const out: string[] = []
              const hangul = /[\u1100-\u11ff\u3130-\u318f\uac00-\ud7af]/
              for (const word of text.split(/[\s\p{P}\p{S}]+/u)) {
                if (!word) continue
                out.push(word)
                if (!hangul.test(word)) continue
                const chars = Array.from(word)
                for (let i = 0; i + 1 < chars.length; i++) out.push(chars[i] + chars[i + 1])
              }
              return out
            }
          },
          searchOptions: { fuzzy: 0.15, prefix: true }
        },
        locales: {
          root: { translations: S.root.search },
          ko: { translations: S.ko.search }
        }
      }
    }
  }
})
