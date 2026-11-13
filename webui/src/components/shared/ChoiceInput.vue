<template>
  <el-select
    v-model="model"
    filterable
    :filter-method="filterOptions"
    default-first-option
    clearable
    :reserve-keyword="false"
    value-on-clear=""
    :placeholder="placeholder || t('choices.placeholder')"
    style="width: 100%"
    @visible-change="
      (visible: boolean) => {
        if (!visible) query = ''
      }
    "
  >
    <el-option
      v-if="query && !options.some((option) => option.value === query)"
      :value="query"
      :label="`${t('editor.use_input')}${query}`"
    />
    <el-option
      v-for="option in filteredOptions"
      :key="option.value"
      :value="option.value"
      :label="choiceLabel(option, t)"
    />
  </el-select>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from '../../utils/i18n'
import { choiceLabel, type FormChoice } from '../../utils/formChoices'

const props = defineProps<{ options: FormChoice[]; placeholder?: string }>()
const model = defineModel<string>({ required: true })
const { t } = useI18n()
const query = ref('')
const filteredOptions = computed(() =>
  props.options.filter((option) =>
    choiceLabel(option, t).toLowerCase().includes(query.value.toLowerCase())
  )
)
function filterOptions(value: string) {
  query.value = value
}
</script>
