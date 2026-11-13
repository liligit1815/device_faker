import type { RuntimeProfile } from '../types'
import { normalizeSimSlots } from './simSlotForm.ts'
import { gpuFormError, gpuToForm } from './gpuForm.ts'
import { cpuFormError, cpuToForm } from './cpuForm.ts'
import { locationFormError, locationToForm } from './locationForm.ts'
import { networkFormError, networkToForm } from './networkForm.ts'
import { identityFieldError, identityKeys } from './identityForm.ts'

export const MAX_CONFIG_BYTES = 1024 * 1024
export const DEVICE_STRING_KEYS = [
  'manufacturer',
  'brand',
  'model',
  'device',
  'product',
  'hardware',
  'board',
  'soc_model',
  'name',
  'marketname',
  'fingerprint',
  'build_id',
  'display_id',
  'incremental',
  'security_patch',
  'characteristics',
  'android_version',
] as const
export const DEVICE_KEYS = [
  ...DEVICE_STRING_KEYS,
  'runtime',
  'sdk_int',
  'dpi',
  'custom_props',
  'force_denylist_unmount',
  'companion_resetprop',
  'hide_maps',
] as const
export const TEMPLATE_KEYS = [
  ...DEVICE_KEYS,
  'packages',
  'version',
  'version_code',
  'author',
  'description',
]

const runtimeStrings = [
  'imei',
  'meid',
  'imsi',
  'phone_number',
  'device_id',
  'sim_serial',
  'sim_operator',
  'sim_operator_name',
  'sim_country_iso',
  'network_operator',
  'network_operator_name',
  'network_country_iso',
  'wifi_ssid',
  'wifi_bssid',
  'wifi_mac',
  'local_ipv4',
  'android_id',
  'gsf_id',
  'udid_adapter',
  'udid',
  'gpu_vendor',
  'gpu_renderer',
  'gpu_version',
  'gpu_capability_mode',
  'cpu_name',
  'cpu_hardware',
]
const runtimeNumbers = [
  'sim_state',
  'network_type',
  'phone_type',
  'cpu_cores',
  'latitude',
  'longitude',
  'altitude',
  'accuracy',
]
export function assertKeys(
  value: Record<string, unknown>,
  keys: readonly string[],
  context: string
) {
  for (const [key, item] of Object.entries(value)) {
    if (item !== undefined && !keys.includes(key))
      throw new Error(`${context}.${key}: 不支持的字段`)
  }
}
export function strictRuntime(value: unknown): RuntimeProfile {
  if (!value || typeof value !== 'object' || Array.isArray(value))
    throw new Error('runtime: 必须是配置表')
  const source = value as Record<string, unknown>
  assertKeys(
    source,
    [...runtimeStrings, ...runtimeNumbers, 'gpu_extensions', 'sim_slots'],
    'runtime'
  )
  const result: RuntimeProfile = {}
  for (const [key, item] of Object.entries(source)) {
    if (item === undefined) continue
    if (key === 'sim_slots') {
      result[key] = normalizeSimSlots(item)
      continue
    }
    if (runtimeStrings.includes(key)) {
      if (
        typeof item !== 'string' ||
        new TextEncoder().encode(item).length > 4096 ||
        item.includes('\0')
      )
        throw new Error(`runtime.${key}: 必须是有效字符串（最多 4096 字节）`)
    } else if (runtimeNumbers.includes(key)) {
      if (typeof item !== 'number' || !Number.isFinite(item))
        throw new Error(`runtime.${key}: 必须是有限数值`)
    } else if (!Array.isArray(item) || item.some((v) => typeof v !== 'string')) {
      throw new Error(`runtime.${key}: 必须是字符串数组`)
    }
    result[key] = Array.isArray(item) ? ([...item] as string[]) : (item as string | number)
  }
  for (const key of identityKeys) {
    if (
      source[key] !== undefined &&
      (source[key] === '' || identityFieldError(key, String(source[key])))
    )
      throw new Error(`runtime.${key}: 格式或范围无效`)
  }
  for (const [group, error] of [
    ['GPU', gpuFormError(gpuToForm(result))],
    ['CPU', cpuFormError(cpuToForm(result))],
    ['位置', locationFormError(locationToForm(result))],
    ['网络', networkFormError(networkToForm(result))],
  ])
    if (error) throw new Error(`runtime.${group}: ${error}`)
  if (
    (source.gpu_version !== undefined || source.gpu_extensions !== undefined) &&
    (!source.gpu_capability_mode || source.gpu_capability_mode === 'preserve')
  )
    throw new Error('runtime.GPU: 版本和扩展需要选择过滤或实验模式')
  return result
}
export function numericSetting(value: unknown, key: 'sdk_int' | 'dpi') {
  if (value === undefined) return undefined
  if (key === 'sdk_int' && value === '__DELETE__') return value
  const min = key === 'dpi' ? 120 : 1,
    max = key === 'dpi' ? 640 : 2147483647
  if (typeof value !== 'number' || !Number.isInteger(value) || value < min || value > max)
    throw new Error(
      key === 'dpi' ? 'DPI 必须是 120–640 的整数' : 'Android API 级别必须是 1–2147483647 的整数'
    )
  return value
}
export function formNumber(value: string, key: 'sdk_int' | 'dpi') {
  if (value === '') return undefined
  if (key === 'sdk_int' && value === '__DELETE__') return value
  if (!/^\d+$/.test(value))
    throw new Error(
      key === 'dpi' ? 'DPI 必须是 120–640 的整数' : 'Android API 级别必须是正整数或 __DELETE__'
    )
  return numericSetting(Number(value), key)
}
export function checkConfigSize(content: string) {
  if (new TextEncoder().encode(content).length > MAX_CONFIG_BYTES)
    throw new Error('配置不能超过 1 MiB')
}
