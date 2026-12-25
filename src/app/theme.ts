import { useSyncExternalStore } from 'react'

export type Theme = 'system' | 'light' | 'dark'

const KEY = 'theme'
const THEMES: readonly Theme[] = ['system', 'light', 'dark']
const systemDark = window.matchMedia('(prefers-color-scheme: dark)')
const listeners = new Set<() => void>()

function load(): Theme {
  try {
    return THEMES.find((t) => t === localStorage.getItem(KEY)) ?? 'system'
  } catch {
    return 'system'
  }
}

let theme = load()

function apply() {
  const dark = theme === 'dark' || (theme === 'system' && systemDark.matches)
  document.documentElement.dataset.theme = dark ? 'dark' : 'light'
}

/** 화면을 그리기 전에 한 번 부른다. 그 뒤로는 시스템 설정이 바뀌면 따라간다. */
export function startTheme() {
  apply()
  systemDark.addEventListener('change', apply)
}

export function setTheme(next: Theme) {
  theme = next
  apply()
  try {
    localStorage.setItem(KEY, next)
  } catch {
    // 저장하지 못해도 이번에 켠 동안에는 고른 스타일을 쓴다.
  }
  listeners.forEach((notify) => notify())
}

const subscribe = (notify: () => void) => {
  listeners.add(notify)
  return () => { listeners.delete(notify) }
}

export const useTheme = () => useSyncExternalStore(subscribe, () => theme)
