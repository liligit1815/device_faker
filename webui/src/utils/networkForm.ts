import type { DeviceInfo } from '../types'
type Runtime = NonNullable<DeviceInfo['runtime']>
const keys = ['wifi_ssid', 'wifi_bssid', 'wifi_mac', 'local_ipv4', 'network_type'] as const
export type NetworkFormData = Record<(typeof keys)[number], string>
export const networkTypes = [
  'UNKNOWN',
  'GPRS',
  'EDGE',
  'UMTS',
  'CDMA',
  'EVDO_0',
  'EVDO_A',
  '1xRTT',
  'HSDPA',
  'HSUPA',
  'HSPA',
  'IDEN',
  'EVDO_B',
  'LTE',
  'EHRPD',
  'HSPAP',
  'GSM',
  'TD_SCDMA',
  'IWLAN',
  'LTE_CA',
  'NR',
] as const
export function networkToForm(runtime: Runtime = {}): NetworkFormData {
  return Object.fromEntries(keys.map((key) => [key, String(runtime[key] ?? '')])) as NetworkFormData
}
export function networkFormError(form: NetworkFormData): string | undefined {
  if (form.wifi_ssid.includes('\0') || new TextEncoder().encode(form.wifi_ssid).length > 32)
    return 'ssid_invalid'
  for (const key of ['wifi_bssid', 'wifi_mac'] as const) {
    if (form[key] && !/^(?:[0-9a-fA-F]{2}:){5}[0-9a-fA-F]{2}$/u.test(form[key]))
      return 'mac_invalid'
  }
  if (form.local_ipv4) {
    const parts = form.local_ipv4.split('.')
    if (
      parts.length !== 4 ||
      parts.some((part) => !/^(?:0|[1-9][0-9]{0,2})$/u.test(part) || Number(part) > 255)
    )
      return 'ipv4_invalid'
  }
  if (form.network_type && !/^(?:0|[1-9]|1[0-9]|20)$/u.test(form.network_type))
    return 'type_invalid'
}
export function networkFromForm(form: NetworkFormData, existing: Runtime = {}): Runtime {
  const error = networkFormError(form)
  if (error) throw new Error(`Invalid network configuration: ${error}`)
  const runtime = { ...existing }
  for (const key of keys) {
    delete runtime[key]
    if (form[key] !== '') runtime[key] = key === 'network_type' ? Number(form[key]) : form[key]
  }
  return runtime
}
