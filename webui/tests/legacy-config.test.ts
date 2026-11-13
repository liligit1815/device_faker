import { test } from 'node:test'
import assert from 'node:assert/strict'
import { legacyMappingRequests } from '../src/utils/legacyConfig.ts'
import { sanitizeConfigForSave } from '../src/utils/config.ts'

test('legacy mapping settings are reported and removed without losing profiles', () => {
  const old = {
    default_hide_maps: ['build_prop'],
    apps: [
      { package: 'test.app', hide_maps: ['default_prop'], runtime: { imei: '123456789012345' } },
    ],
    templates: { old: { hide_maps: ['vendor'], model: 'Test' }, blank: { hide_maps: [' ', ''] } },
  }
  assert.equal(legacyMappingRequests(old), 3)
  const saved = sanitizeConfigForSave(old)
  assert.equal(legacyMappingRequests(saved), 0)
  assert.deepEqual(saved.apps, [{ package: 'test.app', runtime: { imei: '123456789012345' } }])
  assert.deepEqual(saved.templates, { old: { model: 'Test' } })
  for (const malformed of [
    null,
    [],
    { apps: null, templates: [] },
    { default_hide_maps: [null, '', ' '] },
  ]) {
    assert.equal(legacyMappingRequests(malformed), 0)
  }
})
