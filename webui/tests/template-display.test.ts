import assert from 'node:assert/strict'
import test from 'node:test'
import { brandLabel, brands, choiceLabel, countries } from '../src/utils/formChoices.ts'
import { choiceMessages } from '../src/utils/choiceMessages.ts'
import { templateSummary } from '../src/utils/templateSummary.ts'
import {
  identityFromForm,
  identityToForm,
  simStates,
  phoneTypes,
} from '../src/utils/identityForm.ts'
import { networkTypes } from '../src/utils/networkForm.ts'

const zh = (key: string): string =>
  String(choiceMessages.zh[key.slice(8) as keyof typeof choiceMessages.zh])

test('localized suggestions keep protocol values and unknown/custom brand spelling', () => {
  const original = structuredClone(brands)
  assert.equal(brandLabel('nubia', zh), '努比亚 · nubia')
  assert.equal(brandLabel('Custom Brand 001', zh), 'Custom Brand 001')
  assert.equal(brandLabel('OPPO', zh), 'OPPO')
  assert.deepEqual(brands, original)
  const china = countries.find((item) => item.value === 'cn')!
  assert.equal(choiceLabel(china, zh), '中国大陆 · cn')
  const form = identityToForm({ imsi: '001010123456789', sim_state: 0, phone_type: 0 })
  form.sim_country_iso = china.value
  assert.deepEqual(identityFromForm(form), {
    imsi: '001010123456789',
    sim_state: 0,
    phone_type: 0,
    sim_country_iso: 'cn',
  })
  form.sim_country_iso = 'nz' // valid country outside suggestions
  assert.equal(identityFromForm(form).sim_country_iso, 'nz')
  form.sim_country_iso = ''
  assert.equal(identityFromForm(form).sim_country_iso, undefined)
})

test('every closed enum has localized labels at the original numeric indices', () => {
  for (const locale of Object.values(choiceMessages)) {
    for (const [labels, values] of [
      [locale.sim_state, simStates],
      [locale.phone_type, phoneTypes],
      [locale.network_type, networkTypes],
    ]) {
      assert.equal(labels.length, values.length)
      assert.ok(labels.every((label) => typeof label === 'string' && label.length > 0))
    }
  }
  assert.equal(choiceMessages.zh.sim_state[5], '已就绪')
  assert.equal(choiceMessages.zh.network_type[20], 'NR（5G）')
})

test('template summary detects zero and explicit empty extensions without exposing identifiers', () => {
  const template = {
    runtime: {
      gpu_extensions: [],
      latitude: 0,
      longitude: 0,
      network_type: 0,
      phone_type: 0,
      imsi: '001010123456789',
      cpu_name: '',
      sim_slots: { '0': { sim_state: 0 }, '1': {}, '2': { imsi: '' } },
    },
  }
  const before = structuredClone(template)
  assert.deepEqual(templateSummary(template), {
    groups: ['gpu', 'identity', 'sim', 'network', 'location'],
    slots: 1,
  })
  assert.deepEqual(template, before)
  assert.deepEqual(templateSummary({ runtime: { gpu_capability_mode: 'preserve' } }), {
    groups: [],
    slots: 0,
  })
})
