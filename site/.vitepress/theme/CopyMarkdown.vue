<script setup lang="ts">
// "Copy markdown" at the right end of the page title row, as on docs.nestjs.com.
// The build writes every page's source next to its .html (config.mts, buildEnd), so the
// button fetches /<page>.md and copies it verbatim. The chevron opens a small menu with
// the raw file and the source on GitHub.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useData, withBase } from 'vitepress'

const REPO = 'https://github.com/junjuny0227/nest-ultrafast'

const LABELS: Record<string, { copy: string; copied: string; failed: string; raw: string; source: string; more: string }> = {
  en: {
    copy: 'Copy markdown',
    copied: 'Copied',
    failed: 'Copy failed',
    raw: 'Open raw markdown',
    source: 'View source on GitHub',
    more: 'More page actions'
  },
  ko: {
    copy: '마크다운 복사',
    copied: '복사됨',
    failed: '복사 실패',
    raw: '원본 마크다운 열기',
    source: 'GitHub에서 소스 보기',
    more: '페이지 작업 더 보기'
  }
}

const { page, frontmatter, lang } = useData()
const t = computed(() => (lang.value.startsWith('ko') ? LABELS.ko : LABELS.en))
const visible = computed(() => !page.value.isNotFound && frontmatter.value.layout !== 'home' && !!page.value.title)
const rawUrl = computed(() => withBase('/' + page.value.relativePath))
const sourceUrl = computed(() => `${REPO}/blob/main/site/src/${page.value.relativePath}`)

const state = ref<'idle' | 'copied' | 'failed'>('idle')
const open = ref(false)
const root = ref<HTMLElement>()
let timer: ReturnType<typeof setTimeout> | undefined

async function writeClipboard(text: string) {
  try {
    await navigator.clipboard.writeText(text)
  } catch {
    // Older browsers and non-secure origins: fall back to a hidden textarea.
    const ta = document.createElement('textarea')
    ta.value = text
    ta.setAttribute('readonly', '')
    ta.style.position = 'fixed'
    ta.style.opacity = '0'
    document.body.appendChild(ta)
    ta.select()
    const ok = document.execCommand('copy')
    ta.remove()
    if (!ok) throw new Error('copy failed')
  }
}

async function copy() {
  open.value = false
  clearTimeout(timer)
  try {
    const res = await fetch(rawUrl.value)
    if (!res.ok) throw new Error(`${res.status}`)
    await writeClipboard(await res.text())
    state.value = 'copied'
  } catch {
    state.value = 'failed'
  }
  timer = setTimeout(() => (state.value = 'idle'), 2000)
}

function onDocClick(e: MouseEvent) {
  if (open.value && root.value && !root.value.contains(e.target as Node)) open.value = false
}

function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') open.value = false
}

watch(() => page.value.relativePath, () => {
  open.value = false
  state.value = 'idle'
})

onMounted(() => {
  document.addEventListener('click', onDocClick)
  document.addEventListener('keydown', onKey)
})

onBeforeUnmount(() => {
  document.removeEventListener('click', onDocClick)
  document.removeEventListener('keydown', onKey)
  clearTimeout(timer)
})
</script>

<template>
  <div v-if="visible" ref="root" class="nu-copy-md" :class="{ open }">
    <button type="button" class="nu-copy-md-main" :class="state" @click="copy">
      <svg v-if="state === 'copied'" viewBox="0 0 24 24" aria-hidden="true">
        <path d="M5 12.5l4.5 4.5L19 7.5" />
      </svg>
      <svg v-else viewBox="0 0 24 24" aria-hidden="true">
        <rect x="8" y="8" width="12" height="12" rx="2" />
        <path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2" />
      </svg>
      <span class="label" aria-live="polite">{{ state === 'copied' ? t.copied : state === 'failed' ? t.failed : t.copy }}</span>
    </button>
    <button
      type="button"
      class="nu-copy-md-toggle"
      :aria-label="t.more"
      :aria-expanded="open"
      aria-haspopup="menu"
      @click="open = !open"
    >
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 10l5 5 5-5" /></svg>
    </button>
    <div v-show="open" class="nu-copy-md-menu" role="menu">
      <button type="button" role="menuitem" @click="copy">{{ t.copy }}</button>
      <a role="menuitem" :href="rawUrl" target="_blank" rel="noopener" @click="open = false">{{ t.raw }}</a>
      <a role="menuitem" :href="sourceUrl" target="_blank" rel="noopener" @click="open = false">{{ t.source }}</a>
    </div>
  </div>
</template>
