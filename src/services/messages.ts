// 백엔드가 보낸 코드를 사람이 읽는 문구로 바꾼다.
import { platform } from './platform'
import type { ApiError, UnavailableReason } from './types'

export interface Message {
  message: string
  cause?: string
  action?: string
}

export function errorMessage({ code, params = {}, detail }: ApiError): Message {
  switch (code) {
    case 'BUSY':
      return { message: '다른 작업이 진행 중입니다', action: '잠시 뒤 다시 시도하기' }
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
    case 'REPOSITORY_NOT_SUPPORTED':
      return {
        message: `${params.repository} 저장소는 담지 않습니다`,
        cause: '지원하지 않는 형식의 저장소', action: '이 저장소의 프로그램은 포맷 후 직접 설치하기',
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
    case 'STALE_ID':
      return { message: '고른 항목이 지난 작업의 것입니다', action: '처음 화면에서 다시 시작하기' }
    case 'BAD_FILE_NAME':
      return { message: '이 이름은 쓸 수 없습니다', cause: '\\ / : * ? " < > | 는 파일 이름에 쓸 수 없음', action: '다른 이름 적기' }
    case 'FILE_EXISTS':
      return { message: '같은 이름의 파일이 있습니다', action: '덮어쓰거나 다른 이름 적기' }
    case 'NO_SPACE':
      return { message: '저장할 공간이 부족합니다', cause: detail, action: '공간을 비우거나 다른 드라이브 고르기' }
    case 'NOT_WRITABLE':
      return { message: '이 위치에 저장할 수 없습니다', cause: detail, action: '다른 드라이브 고르기' }
    case 'VERIFY_FAILED':
      return { message: '저장한 내용이 원래와 다릅니다', cause: '드라이브에 문제가 있을 수 있음', action: '다른 드라이브에 저장하기' }
    case 'NOT_READABLE':
      return { message: '파일을 읽지 못했습니다', cause: detail, action: '드라이브가 연결되어 있는지 확인하기' }
    case 'BAD_INSTALLER':
      return { message: '만든 설치 파일이 깨졌습니다', cause: detail, action: '다시 시도하기' }
    case 'INSTALLER_UNAVAILABLE':
      return { message: '설치 파일을 만들지 못했습니다', cause: detail ?? platform.installerUnavailable, action: '앱을 설치할 때 받은 파일을 직접 옮기기' }
    case 'BAD_PROFILE':
      return { message: '프로필 파일이 아니거나 내용이 깨졌습니다', cause: detail, action: '다른 파일 고르기' }
    case 'PROFILE_CHANGED':
      return { message: '기록한 뒤 프로필의 내용이 바뀌었습니다', action: '직접 고친 것이 아니면 다른 사본으로 복원하세요' }
    case 'NEWER_PROFILE':
      return { message: '더 새로운 버전의 앱이 만든 프로필입니다', action: '앱을 업데이트한 뒤 다시 열기' }
    case 'NETWORK':
      return { message: '인터넷이나 서버에 연결하지 못했습니다', cause: detail, action: '연결을 확인하고 다시 시도하기' }
    case 'NOT_FOUND':
      return { message: '저장소에서 찾지 못했습니다', cause: detail, action: '공식 사이트에서 직접 설치하기' }
    case 'PKG_LOCKED':
      return { message: '다른 설치나 업데이트가 끝나지 않았습니다', cause: detail, action: '끝난 뒤 다시 시도하기' }
    case 'INSTALL_FAILED':
      return { message: '설치하거나 바꾸지 못했습니다', cause: detail, action: '이번 작업 로그에서 원인을 보고 다시 시도하기' }
    case 'SOURCE_REJECTED':
      return {
        message: `${params.repository ? `${params.repository} ` : ''}저장소를 추가하지 못했습니다`,
        cause: detail, action: '다시 시도하거나 공식 사이트에서 직접 설치하기',
      }
    case 'WOULD_REMOVE':
      return { message: '이미 있는 다른 프로그램을 지워야 해서 설치하지 않았습니다', cause: detail, action: '필요하면 직접 설치하기' }
    case 'BAD_VALUE':
      return { message: `이 ${platform.device}에서 쓸 수 없는 값입니다`, cause: detail, action: '시스템 설정에서 직접 바꾸기' }
    case 'BACKUP_FAILED':
      return { message: '바꾸기 전 값을 저장하지 못해 바꾸지 않았습니다', cause: detail, action: '공간을 확인하고 다시 시도하기' }
    case 'AUTH_CANCELLED':
      return { message: '암호 창을 닫아 시작하지 않았습니다', action: '다시 시작하고 암호 입력하기' }
    case 'NOT_AUTHORIZED':
      return { message: '관리자 권한을 얻지 못했습니다', cause: detail, action: '관리자 계정의 암호로 다시 시도하기' }
    case 'INTERNAL':
      return { message: '알 수 없는 오류가 생겼습니다', cause: detail, action: '다시 시도하기' }
  }
}

export function unavailableText(reason: UnavailableReason): string {
  switch (reason) {
    case 'NO_SIGNING_KEY':
      return '저장소의 서명 키가 프로필에 없어 안전하게 받을 수 없음'
    case 'WRONG_ARCH':
      return `이 ${platform.device}의 CPU 종류를 지원하지 않음`
    case 'NOT_IN_RELEASE':
      return platform.notInRelease
    case 'UNKNOWN_ITEM':
      return '이 앱이 모르는 항목. 앱을 업데이트하면 될 수 있음'
    case 'OTHER_OS':
      return '다른 OS에서 기록한 항목'
    case 'SETTING_MISSING':
      return `이 ${platform.device}에 없는 설정`
    case 'FILE_MISSING':
      return `사진 파일이 이 ${platform.device}에 없음`
  }
}
