import type { Drive } from '../services/types'

/** 저장 위치가 포맷할 디스크 안인지: 안전한 드라이브 경로 아래가 아니면 경고한다 */
export function isOnSystemDisk(dir: string, drives: Drive[]) {
  const safe = drives.filter((d) => !d.onSystemDisk).some((d) => dir === d.path || dir.startsWith(d.path + '/'))
  return !safe
}
