<template>
  <section v-if="embedded" class="form-section" :aria-label="title">
    <h3>{{ title }}</h3>
    <slot />
  </section>
  <el-collapse v-else>
    <el-collapse-item :title="title" :name="name">
      <slot />
    </el-collapse-item>
  </el-collapse>
</template>

<script setup lang="ts">
defineProps<{ title: string; name: string; embedded?: boolean }>()
</script>

<style scoped>
.form-section + .form-section {
  margin-top: 1.5rem;
}
h3 {
  margin: 0 0 1rem;
  font-size: 0.875rem;
  font-weight: 600;
  color: var(--text);
}
</style>
