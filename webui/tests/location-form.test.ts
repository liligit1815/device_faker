import assert from 'node:assert/strict'
import test from 'node:test'
import { locationToForm, locationFromForm, locationFormError } from '../src/utils/locationForm.ts'

test('location editing preserves unrelated fields, optional values and zero coordinates', () => {
  const original = {
    latitude: 31.25,
    longitude: 121.5,
    altitude: 30,
    accuracy: 8.5,
    cpu_cores: 3,
    gpu_vendor: 'GPU',
  }
  assert.deepEqual(locationFromForm(locationToForm(original), original), original)
  const edited = { latitude: '0', longitude: '-180', altitude: '', accuracy: '' }
  assert.deepEqual(locationFromForm(edited, original), {
    latitude: 0,
    longitude: -180,
    cpu_cores: 3,
    gpu_vendor: 'GPU',
  })
  assert.deepEqual(locationFromForm(locationToForm(), original), {
    cpu_cores: 3,
    gpu_vendor: 'GPU',
  })
  assert.equal(original.altitude, 30)
})
test('location input rejects partial pairs, non-decimal/non-finite values and f32 accuracy overflow', () => {
  for (const runtime of [{ latitude: 31 }, { longitude: 1 }, { altitude: 0 }, { accuracy: 1 }]) {
    assert.equal(locationFormError(locationToForm(runtime)), 'pair_required')
  }
  for (const latitude of ['91', 'Infinity', 'NaN', '0x10', '1e999', 'one']) {
    assert.equal(
      locationFormError({ latitude, longitude: '0', altitude: '', accuracy: '' }),
      'coordinates_invalid'
    )
  }
  for (const accuracy of ['0', '-1', 'Infinity', '1e50', '1e-50']) {
    assert.equal(
      locationFormError({ latitude: '90', longitude: '180', altitude: '-5', accuracy }),
      'accuracy_invalid'
    )
  }
  assert.equal(
    locationFormError({ latitude: '-90', longitude: '180', altitude: '-5', accuracy: '1e2' }),
    undefined
  )
  assert.equal(
    locationFormError({ latitude: '0', longitude: '0', altitude: 'NaN', accuracy: '' }),
    'altitude_invalid'
  )
})
