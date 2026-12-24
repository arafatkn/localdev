<script setup lang="ts">
import { onMounted, useTemplateRef } from "vue";

defineProps<{ title: string }>();
defineEmits<{ close: [] }>();

const dialog = useTemplateRef("dialog");
onMounted(() => dialog.value?.showModal());
</script>

<template>
  <dialog ref="dialog" :aria-label="title" @cancel.prevent="$emit('close')">
    <h2>{{ title }}</h2>
    <slot />
  </dialog>
</template>

<style scoped>
dialog {
  width: min(560px, calc(100vw - 40px));
  max-height: calc(100vh - 60px);
  padding: 22px 24px 20px;
  overflow: auto;
  border: 1px solid var(--line-raised);
  border-radius: 12px;
  background: var(--raised);
  box-shadow: 0 24px 64px rgb(15 30 45 / 0.3);
  color: inherit;
}

dialog::backdrop {
  background: rgb(23 35 47 / 0.4);
}

h2 {
  margin: 0 0 16px;
  font-size: 17px;
  font-weight: 600;
}
</style>
