import type { Template } from '../types'

const groups = {
  gpu: ['gpu_vendor', 'gpu_renderer', 'gpu_version', 'gpu_extensions'],
  cpu: ['cpu_name', 'cpu_hardware', 'cpu_cores'],
  identity: ['imei', 'meid', 'imsi', 'phone_number', 'device_id', 'android_id', 'gsf_id'],
  sim: [
    'sim_serial',
    'sim_operator',
    'sim_operator_name',
    'sim_country_iso',
    'sim_state',
    'phone_type',
  ],
  network: [
    'wifi_ssid',
    'wifi_bssid',
    'wifi_mac',
    'local_ipv4',
    'network_type',
    'network_operator',
    'network_operator_name',
    'network_country_iso',
  ],
  location: ['latitude', 'longitude', 'altitude', 'accuracy'],
} as const

export function templateSummary(template: Template) {
  const runtime = template.runtime ?? {}
  // Zero and an explicit empty extension list are real settings, not omissions.
  const configured = (value: unknown) => value !== undefined && value !== null && value !== ''
  return {
    groups: Object.entries(groups)
      .filter(([, keys]) => keys.some((key) => configured(runtime[key])))
      .map(([name]) => name),
    slots: Object.values(runtime.sim_slots ?? {}).filter((slot) =>
      Object.values(slot).some(configured)
    ).length,
  }
}
