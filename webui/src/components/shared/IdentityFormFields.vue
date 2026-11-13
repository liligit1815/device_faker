<template>
  <FormSection :title="t('identity.title')" name="identity" :embedded="embedded">
    <el-form-item :label="t('identity.edit_scope')">
      <el-select v-model="selected" style="width: 100%">
        <el-option value="common" :label="t('identity.common')" />
        <el-option
          v-for="index in 8"
          :key="index"
          :value="String(index - 1)"
          :label="`${t('identity.logical_slot')} ${index - 1}`"
        />
      </el-select>
    </el-form-item>
    <el-form-item
      v-for="key in textKeys"
      :key="key"
      :label="t(`identity.${key}`)"
      :error="fieldError(key)"
    >
      <ChoiceInput
        v-if="key === 'sim_country_iso' || key === 'network_country_iso'"
        v-model="activeIdentity[key]"
        :options="countries"
        :placeholder="placeholder"
      />
      <el-input
        v-else
        v-model="activeIdentity[key]"
        :placeholder="placeholder"
        autocomplete="off"
      />
    </el-form-item>
    <el-form-item
      v-for="key in enumKeys"
      :key="key"
      :label="t(`identity.${key}`)"
      :error="fieldError(key)"
    >
      <el-select v-model="activeIdentity[key]" :placeholder="placeholder" style="width: 100%">
        <el-option value="" :label="placeholder" />
        <el-option
          v-for="(_, index) in key === 'sim_state' ? simStates : phoneTypes"
          :key="index"
          :value="String(index)"
          :label="`${t(`choices.${key}.${index}`)} · ${index}`"
        />
      </el-select>
    </el-form-item>
    <el-form-item
      v-if="selected !== 'common'"
      :label="t('identity.network_type')"
      :error="networkError"
    >
      <el-select
        v-model="formData.simSlots[selected].network_type"
        :placeholder="placeholder"
        style="width: 100%"
      >
        <el-option value="" :label="placeholder" />
        <el-option
          v-for="(_, index) in networkTypes"
          :key="index"
          :value="String(index)"
          :label="`${t(`choices.network_type.${index}`)} · ${index}`"
        />
      </el-select>
    </el-form-item>
  </FormSection>
</template>
<script setup lang="ts">
import FormSection from './FormSection.vue'
defineProps<{ embedded?: boolean }>()
import ChoiceInput from './ChoiceInput.vue'
import { countries } from '../../utils/formChoices'
import { computed } from 'vue'
import { useDeviceFakerFormField } from '../../composables/useDeviceFakerForm'
import {
  identityKeys,
  identityFieldError,
  simStates,
  phoneTypes,
  type IdentityKey,
} from '../../utils/identityForm'
import { useI18n } from '../../utils/i18n'
import { networkTypes } from '../../utils/networkForm'
import { simSlotFieldError } from '../../utils/simSlotForm'
const formData = useDeviceFakerFormField()
const { t } = useI18n()
const enumKeys = ['sim_state', 'phone_type'] as const
const selected = defineModel<string>('scope', { default: 'common' })
const activeIdentity = computed(() =>
  selected.value === 'common' ? formData.value.identity : formData.value.simSlots[selected.value]
)
const placeholder = computed(() =>
  t(selected.value === 'common' ? 'identity.real' : 'editor.inherit')
)
const textKeys = computed(() =>
  identityKeys.filter(
    (key) =>
      key !== 'sim_state' &&
      key !== 'phone_type' &&
      (selected.value === 'common' || (key !== 'android_id' && key !== 'gsf_id'))
  )
)
const fieldError = (key: IdentityKey) => {
  const reason = identityFieldError(key, activeIdentity.value[key])
  return reason ? t(`identity.${reason}`) : undefined
}
const networkError = computed(() =>
  selected.value !== 'common' &&
  simSlotFieldError('network_type', formData.value.simSlots[selected.value].network_type)
    ? t('identity.enum_invalid')
    : undefined
)
</script>
