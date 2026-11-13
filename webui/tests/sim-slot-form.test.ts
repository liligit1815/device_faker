import test from 'node:test'
import assert from 'node:assert/strict'
import { simSlotsFromForm, simSlotsToForm, normalizeSimSlots } from '../src/utils/simSlotForm.ts'
import { identityFromForm, identityToForm } from '../src/utils/identityForm.ts'
import { sanitizeConfigForSave, mergeAppConfigWithExisting } from '../src/utils/config.ts'

test('per-slot fields survive common edits and config saves with exact identifiers', () => {
  const original = {
    android_id: '0123456789abcdef',
    phone_number: '+15550000000',
    gpu_vendor: 'GPU',
    sim_slots: {
      '0': { imei: '001234567890123', sim_state: 0 },
      '1': { imsi: '001001234567890', phone_type: 2, network_type: 20 },
    },
  }
  const form = simSlotsToForm(original)
  form['0'].phone_number = '+15550000001'
  form['1'].sim_operator = '00101'
  const result = simSlotsFromForm(form, identityFromForm(identityToForm(original), original))
  assert.equal(result.sim_slots?.['0'].imei, '001234567890123')
  assert.equal(result.sim_slots?.['0'].sim_state, 0)
  assert.equal(result.sim_slots?.['1'].sim_operator, '00101')
  assert.equal(result.sim_slots?.['1'].network_type, 20)
  assert.equal(result.phone_number, original.phone_number)
  assert.equal(result.android_id, original.android_id)
  assert.equal(result.gpu_vendor, original.gpu_vendor)
  assert.equal(original.sim_slots['0'].phone_number, undefined)
  const saved = sanitizeConfigForSave({
    apps: [
      mergeAppConfigWithExisting(
        { package: 'test.app', runtime: result },
        { package: 'test.app', model: 'new' }
      ),
    ],
  })
  assert.deepEqual(saved.apps?.[0].runtime, result)
  assert.deepEqual(simSlotsToForm(result), form)
  const cleared = simSlotsFromForm(simSlotsToForm(), result)
  assert.equal(cleared.sim_slots, undefined)
  assert.equal(cleared.phone_number, original.phone_number)
})

test('SIM imports reject unknown scopes, unsupported keys and incorrectly typed identifiers', () => {
  for (const value of [
    [],
    null,
    '0',
    { '01': {} },
    { '8': {} },
    { '37': {} },
    { '-1': {} },
    { '0': { imei: 123 } },
    { '0': { network_type: '20' } },
    { '0': { network_type: 21 } },
    { '0': { sim_state: 12 } },
    { '0': { android_id: '0123456789abcdef' } },
    { '0': { latitude: 1 } },
    { '0': { sim_operator: '1234' } },
    { '0': { sim_country_iso: 'CN' } },
    { '0': { device_id: 'x\0y' } },
  ]) {
    assert.throws(() => normalizeSimSlots(value))
    assert.throws(() =>
      sanitizeConfigForSave({ apps: [{ package: 'test.app', runtime: { sim_slots: value } }] })
    )
  }
  const form = simSlotsToForm()
  form['1'].imei = 'invalid'
  assert.throws(() => simSlotsFromForm(form))
  form['1'].imei = ''
  form['1'].network_type = 'NaN'
  assert.throws(() => simSlotsFromForm(form))
})
