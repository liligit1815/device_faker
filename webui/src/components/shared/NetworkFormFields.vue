<template>
  <FormSection :title="t('network.title')" name="network" :embedded="embedded">
    <el-form-item v-for="key in keys" :key="key" :label="t(`network.${key}`)">
      <el-input v-model="formData.network[key]" :placeholder="t('network.real')" />
    </el-form-item>
    <el-form-item :label="t('network.network_type')">
      <el-select v-model="formData.network.network_type" style="width: 100%">
        <el-option value="" :label="t('network.real')" />
        <el-option
          v-for="(_, index) in networkTypes"
          :key="index"
          :value="String(index)"
          :label="`${t(`choices.network_type.${index}`)} · ${index}`"
        />
      </el-select>
    </el-form-item>
    <p v-if="error" class="network-error" role="alert">{{ t(`network.${error}`) }}</p>
  </FormSection>
</template>
<script setup lang="ts">
import FormSection from './FormSection.vue'
defineProps<{ embedded?: boolean }>()
import { computed } from 'vue'
import { useDeviceFakerFormField } from '../../composables/useDeviceFakerForm'
import { networkFormError, networkTypes } from '../../utils/networkForm'
import { useI18n } from '../../utils/i18n'
const keys = ['wifi_ssid', 'wifi_bssid', 'wifi_mac', 'local_ipv4'] as const
const formData = useDeviceFakerFormField()
const { t } = useI18n()
const error = computed(() => networkFormError(formData.value.network))
</script>
<style scoped>
.network-error {
  font-size: 0.875rem;
  line-height: 1.6;
  margin: 0 0 0.75rem;
}
.network-error {
  color: var(--el-color-warning);
}
</style>
