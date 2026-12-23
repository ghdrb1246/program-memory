// 백엔드가 보낸 코드를 사람이 읽는 문구로 바꾼다.
import { platform } from './platform'
import type { ApiError } from './types'

export interface Message {
  message: string
  cause?: string
  action?: string
}

export function errorMessage({ code, params = {}, detail }: ApiError): Message {
  switch (code) {
    case 'BUSY':
      return { message: '다른 스캔이 진행 중입니다', action: '잠시 뒤 다시 시도하기' }
    case 'CANCELLED':
      return { message: '스캔을 멈췄습니다', action: '다시 스캔하기' }
    case 'SOURCE_FAILED':
      return { message: `${platform.sourceName(params.source)} 목록을 읽지 못했습니다`, cause: detail, action: '다시 스캔하기' }
    case 'REPOSITORY_HAS_CREDENTIALS':
      return {
        message: `${params.repository} 저장소는 담지 않습니다`,
        cause: '주소에 아이디와 암호가 들어 있음', action: '이 저장소의 프로그램은 포맷 후 직접 설치하기',
      }
    case 'REPOSITORY_KEY_MISSING':
      return {
        message: `${params.repository} 저장소의 서명 키를 찾지 못했습니다`,
        cause: '키가 없으면 안전하게 복원할 수 없음', action: '이 저장소의 프로그램은 포맷 후 직접 설치하기',
      }
    case 'SETTINGS_MISSING':
      return {
        message: `설정 ${params.count}개는 건너뛰었습니다`,
        cause: `이 ${platform.device}의 ${platform.shortName}에 없는 설정: ${detail}`,
      }
    case 'APT_LISTS_MISSING':
      return {
        message: '저장소에 없는 프로그램을 가려내지 못했습니다',
        cause: '이 PC에 저장소 목록이 없음', action: '소프트웨어 업데이트를 한 번 실행한 뒤 다시 스캔하기',
      }
    case 'BASELINE_MISSING':
      return {
        message: '기본으로 깔린 프로그램이 목록에 섞여 있을 수 있습니다',
        cause: `${platform.shortName} ${params.version}의 기본 목록이 없음`, action: '필요 없는 항목의 체크 풀기',
      }
    case 'INTERNAL':
      return { message: '알 수 없는 오류가 생겼습니다', cause: detail, action: '다시 시도하기' }
  }
}
