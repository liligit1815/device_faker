import type { DeviceInfo } from '../types'

type Runtime = NonNullable<DeviceInfo['runtime']>
export const identityKeys = [
  'imei',
  'meid',
  'imsi',
  'phone_number',
  'device_id',
  'android_id',
  'gsf_id',
  'sim_serial',
  'sim_operator',
  'sim_operator_name',
  'sim_country_iso',
  'sim_state',
  'phone_type',
  'network_operator',
  'network_operator_name',
  'network_country_iso',
] as const
export type IdentityKey = (typeof identityKeys)[number]
export type IdentityFormData = Record<IdentityKey, string>
export const simStates = [
  'UNKNOWN',
  'ABSENT',
  'PIN_REQUIRED',
  'PUK_REQUIRED',
  'NETWORK_LOCKED',
  'READY',
  'NOT_READY',
  'PERM_DISABLED',
  'CARD_IO_ERROR',
  'CARD_RESTRICTED',
  'LOADED',
  'PRESENT',
] as const
export const phoneTypes = ['NONE', 'GSM', 'CDMA', 'SIP'] as const

export function identityToForm(runtime: Runtime = {}): IdentityFormData {
  return Object.fromEntries(
    identityKeys.map((key) => [key, String(runtime[key] ?? '')])
  ) as IdentityFormData
}

export function identityFieldError(key: IdentityKey, value: string): string | undefined {
  if (value === '') return
  if (value.includes('\0') || new TextEncoder().encode(value).length > 4096) return 'text_invalid'
  switch (key) {
    case 'imei':
      if (!/^[0-9]{15}$/u.test(value)) return 'imei_invalid'
      break
    case 'meid':
      if (!/^[0-9a-fA-F]{14}$/u.test(value)) return 'meid_invalid'
      break
    case 'imsi':
      if (!/^[0-9]{5,15}$/u.test(value)) return 'imsi_invalid'
      break
    case 'sim_serial':
      if (!/^[0-9]{18,22}$/u.test(value)) return 'serial_invalid'
      break
    case 'android_id':
      if (!/^[0-9a-fA-F]{16}$/u.test(value)) return 'android_invalid'
      break
    case 'gsf_id':
      if (!/^[0-9]+$/u.test(value) || BigInt(value) > 18446744073709551615n) return 'gsf_invalid'
      break
    case 'sim_operator':
    case 'network_operator':
      if (!/^[0-9]{5,6}$/u.test(value)) return 'operator_invalid'
      break
    case 'sim_country_iso':
    case 'network_country_iso':
      if (!/^[a-z]{2}$/u.test(value)) return 'country_invalid'
      break
    case 'phone_type':
      if (!/^[0-3]$/u.test(value)) return 'enum_invalid'
      break
    case 'sim_state':
      if (!/^(?:[0-9]|1[01])$/u.test(value)) return 'enum_invalid'
      break
  }
}

export function identityFormError(
  form: IdentityFormData
): { key: IdentityKey; reason: string } | undefined {
  for (const key of identityKeys) {
    const reason = identityFieldError(key, form[key])
    if (reason) return { key, reason }
  }
}

export function identityFromForm(form: IdentityFormData, existing: Runtime = {}): Runtime {
  const error = identityFormError(form)
  if (error) throw new Error(`Invalid identity configuration: ${error.key}/${error.reason}`)
  const runtime = { ...existing }
  for (const key of identityKeys) {
    delete runtime[key]
    if (form[key] !== '')
      runtime[key] = key === 'sim_state' || key === 'phone_type' ? Number(form[key]) : form[key]
  }
  return runtime
}
