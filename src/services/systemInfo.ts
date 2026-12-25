import { use } from 'react'
import { api } from './api'
import { platform } from './platform'

/** 읽지 못해도 화면은 떠야 하므로 OS의 일반 이름으로 대신한다. */
const systemInfo = api.systemInfo().catch(() => ({ osName: platform.shortName, schemaVersion: 1, appVersion: '' }))

export const useSystemInfo = () => use(systemInfo)
