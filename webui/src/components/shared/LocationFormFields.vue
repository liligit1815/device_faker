<template>
  <FormSection :title="t('location.title')" name="location" :embedded="embedded">
    <div class="coordinate-grid">
      <el-form-item v-for="key in keys" :key="key" :label="t(`location.${key}`)">
        <el-input
          v-model="formData.location[key]"
          inputmode="decimal"
          :placeholder="t('location.real')"
        />
      </el-form-item>
    </div>
    <p v-if="error" class="location-error" role="alert">{{ t(`location.${error}`) }}</p>
  </FormSection>
</template>
<script setup lang="ts">
import FormSection from './FormSection.vue'
defineProps<{ embedded?: boolean }>()
import { computed } from 'vue'
import { useDeviceFakerFormField } from '../../composables/useDeviceFakerForm'
import { locationFormError } from '../../utils/locationForm'
import { useI18n } from '../../utils/i18n'
const keys = ['latitude', 'longitude', 'altitude', 'accuracy'] as const
const formData = useDeviceFakerFormField()
const { t } = useI18n()
const error = computed(() => locationFormError(formData.value.location))
</script>
<style scoped>
.coordinate-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 0 0.875rem;
}
.coordinate-grid .el-form-item {
  min-width: 0;
}
@media (max-width: 359px) {
  .coordinate-grid {
    grid-template-columns: minmax(0, 1fr);
  }
}
.location-error {
  font-size: 0.875rem;
  line-height: 1.6;
  margin: 0 0 0.75rem;
}
.location-error {
  color: var(--el-color-warning);
}
</style>
