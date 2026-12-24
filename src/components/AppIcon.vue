<script setup lang="ts">
const paths = {
  chevron: "M6 4l4 4-4 4",
  play: "M5 3.5v9l7-4.5z",
  stop: "M4.5 4.5h7v7h-7z",
  restart: "M13 8a5 5 0 1 1-1.6-3.7M13 2.5v2.7h-2.7",
  edit: "M10.5 3l2.5 2.5L5.5 13H3v-2.5zM9 4.5L11.5 7",
  trash: "M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.5 8.5h6l.5-8.5M7 7v3.5M9 7v3.5",
  plus: "M8 3.5v9M3.5 8h9",
  close: "M4 4l8 8M12 4l-8 8",
  external: "M6.5 4H4v8h8V9.5M9 3.5h3.5V7M12.5 3.5L7.5 8.5",
  folder: "M2.5 12.5v-9h4L8 5h5.5v7.5z",
  rows: "M2.5 4h11M2.5 8h11M2.5 12h11",
  expand: "M5 6l3-3 3 3M5 10l3 3 3-3",
  collapse: "M5 3l3 3 3-3M5 13l3-3 3 3",
};
defineProps<{ name: keyof typeof paths }>();
</script>

<template>
  <svg class="icon" :class="{ solid: name === 'play' || name === 'stop' }" viewBox="0 0 16 16" aria-hidden="true">
    <path :d="paths[name]" />
  </svg>
</template>

<style scoped>
.icon {
  flex: none;
  width: 16px;
  height: 16px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.4;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.solid {
  fill: currentColor;
}
</style>
