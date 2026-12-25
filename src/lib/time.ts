const two = (n: number) => String(n).padStart(2, '0')

export function nowTime() {
  const d = new Date()
  return `${two(d.getHours())}:${two(d.getMinutes())}`
}

/** 이 PC의 시간대로 보여 준다: "2026-12-24 17:39" */
export function dateTime(time: string | Date) {
  const d = new Date(time)
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}:${two(d.getMinutes())}`
}

export const nowDateTime = () => dateTime(new Date())
