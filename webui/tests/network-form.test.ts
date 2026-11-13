import assert from 'node:assert/strict'
import test from 'node:test'
import { networkToForm, networkFromForm, networkFormError } from '../src/utils/networkForm.ts'
test('network editor preserves other groups and keeps explicit UNKNOWN distinct from missing', () => {
  const original = {
    wifi_ssid: '测试网络',
    wifi_mac: '02:11:22:33:44:55',
    local_ipv4: '192.168.2.5',
    network_type: 20,
    cpu_cores: 3,
    latitude: 31.25,
    longitude: 121.5,
  }
  assert.deepEqual(networkFromForm(networkToForm(original), original), original)
  assert.deepEqual(networkFromForm(networkToForm({ network_type: 0 }), original), {
    network_type: 0,
    cpu_cores: 3,
    latitude: 31.25,
    longitude: 121.5,
  })
  assert.deepEqual(networkFromForm(networkToForm(), original), {
    cpu_cores: 3,
    latitude: 31.25,
    longitude: 121.5,
  })
})
test('network editor validates bytes, MAC octets, strict IPv4 and radio enums', () => {
  for (const runtime of [{ wifi_ssid: '名'.repeat(11) }, { wifi_ssid: 'a\0b' }])
    assert.equal(networkFormError(networkToForm(runtime)), 'ssid_invalid')
  for (const wifi_mac of ['02:1:22:33:44:55', '02:11:22:33:44:555', '02:11:22:33:44:GG'])
    assert.equal(networkFormError(networkToForm({ wifi_mac })), 'mac_invalid')
  for (const local_ipv4 of ['192.168.001.1', '1.2.3.256', '1.2.3', '-1.2.3.4', '1.2.3.4 '])
    assert.equal(networkFormError(networkToForm({ local_ipv4 })), 'ipv4_invalid')
  for (const network_type of [-1, 21, 1.5])
    assert.equal(networkFormError(networkToForm({ network_type })), 'type_invalid')
  assert.equal(
    networkFormError(
      networkToForm({
        wifi_ssid: `${'名'.repeat(10)}ab`,
        wifi_bssid: '02:AA:bb:33:44:55',
        local_ipv4: '0.0.0.0',
        network_type: 0,
      })
    ),
    undefined
  )
})
