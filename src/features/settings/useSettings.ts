import { useRef, useState } from 'react'

/** 앱 설정을 여닫는다. 닫으면 보던 위치로 돌아온다. */
export function useSettings() {
  const [open, setOpen] = useState(false)
  const scrollY = useRef(0)
  return {
    open,
    show: () => {
      if (open) return
      scrollY.current = window.scrollY
      setOpen(true)
      requestAnimationFrame(() => window.scrollTo(0, 0))
    },
    hide: () => {
      if (!open) return
      setOpen(false)
      requestAnimationFrame(() => window.scrollTo(0, scrollY.current))
    },
  }
}
