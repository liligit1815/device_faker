import assert from 'node:assert/strict'
import test from 'node:test'
import { mergeAppConfigWithExisting, sanitizeConfigForSave } from '../src/utils/config.ts'

test('saving Build fields retains runtime values and intentional empty arrays', () => {
  const runtime = {
    android_id: '1234567890abcdef',
    wifi_ssid: '测试网络',
    gpu_capability_mode: 'filter',
    gpu_extensions: [],
    latitude: -30.5,
    longitude: 0,
  }
  const app = mergeAppConfigWithExisting(
    { package: 'test.app@10', runtime },
    { package: 'test.app@10', model: 'new' }
  )
  const result = sanitizeConfigForSave({ apps: [app] })
  assert.deepEqual(result.apps?.[0]?.runtime, runtime)
  assert.equal(result.apps?.[0]?.model, 'new')
})

test('invalid runtime data blocks a save rather than being discarded', () => {
  assert.throws(() =>
    sanitizeConfigForSave({ apps: [{ package: 'test.app', runtime: { latitude: NaN } }] })
  )
})
