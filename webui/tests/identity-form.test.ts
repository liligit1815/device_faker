import { test } from 'node:test'
import assert from 'node:assert/strict'
import { identityFromForm, identityToForm, identityFieldError } from '../src/utils/identityForm.ts'
import { sanitizeConfigForSave } from '../src/utils/config.ts'

test('identifiers retain long integers, leading zeros, independent fields and explicit zero enums', () => {
  const existing = { gpu_vendor: 'GPU', latitude: 0, longitude: 0, phone_number: 'old' }
  const form = identityToForm(existing)
  Object.assign(form, {
    imei: '001234567890123',
    meid: '00123456789ABC',
    imsi: '001001234567890',
    android_id: '0123456789abcdef',
    gsf_id: '18446744073709551615',
    sim_operator: '00101',
    sim_state: '0',
    phone_type: '0',
    phone_number: '',
  })
  const result = identityFromForm(form, existing)
  assert.equal(result.gsf_id, '18446744073709551615')
  assert.equal(result.imei, '001234567890123')
  assert.equal(result.sim_operator, '00101')
  assert.equal(result.sim_state, 0)
  assert.equal(result.phone_type, 0)
  assert.equal(result.phone_number, undefined)
  assert.equal(result.gpu_vendor, 'GPU')
  assert.equal(result.latitude, 0)
  assert.equal(existing.phone_number, 'old')
  assert.deepEqual(identityToForm(result), form)
  assert.equal(
    sanitizeConfigForSave({ apps: [{ package: 'test.app', runtime: result }] }).apps?.[0].runtime
      ?.gsf_id,
    result.gsf_id
  )
  assert.deepEqual(identityFromForm(identityToForm(), result), {
    gpu_vendor: 'GPU',
    latitude: 0,
    longitude: 0,
  })
})

test('identity editor rejects malformed IDs, u64 overflow and invalid enums before saving', () => {
  for (const [key, value] of [
    ['imei', '123'],
    ['meid', '1234567890ABCG'],
    ['imsi', '1234'],
    ['sim_serial', '1'.repeat(23)],
    ['android_id', '0x1234567890abcd'],
    ['gsf_id', '18446744073709551616'],
    ['gsf_id', '1e10'],
    ['gsf_id', '-1'],
    ['gsf_id', '1.0'],
    ['sim_operator', '1234'],
    ['network_operator', '1234567'],
    ['sim_country_iso', 'CN'],
    ['network_country_iso', 'chn'],
    ['sim_state', '12'],
    ['phone_type', '4'],
    ['phone_number', 'x\0y'],
    ['device_id', '界'.repeat(1366)],
  ] as const) {
    const form = identityToForm()
    form[key] = value
    assert.ok(identityFieldError(key, value), key)
    assert.throws(() => identityFromForm(form), undefined, key)
  }
  assert.equal(identityFieldError('gsf_id', '0'), undefined)
  assert.equal(identityFieldError('phone_number', '+86 13800000000'), undefined)
  assert.equal(identityFieldError('sim_operator_name', '测试运营商'), undefined)
})
