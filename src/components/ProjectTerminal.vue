<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, useTemplateRef } from "vue";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { openUrl } from "@tauri-apps/plugin-opener";
import { attachTerminal, resizeTerminal, writeInput } from "../api";

const props = defineProps<{ id: string; label: string }>();

const host = useTemplateRef("host");
const blank = ref(true);
const cleanup: (() => void)[] = [];

const theme = {
  background: "#17232f",
  foreground: "#d3dde6",
  cursor: "#d3dde6",
  cursorAccent: "#17232f",
  selectionBackground: "#3b5670",
  black: "#0f1922",
  red: "#f0837a",
  green: "#6fcf9f",
  yellow: "#e3bd6b",
  blue: "#7fb2f0",
  magenta: "#c9a0ea",
  cyan: "#6cc8d4",
  white: "#d3dde6",
  brightBlack: "#8295a6",
  brightRed: "#ffa29a",
  brightGreen: "#93e3ba",
  brightYellow: "#f4d58c",
  brightBlue: "#a5cbfa",
  brightMagenta: "#ddbef6",
  brightCyan: "#95dfe8",
  brightWhite: "#ffffff",
};

onMounted(async () => {
  let gone = false;
  cleanup.push(() => (gone = true));
  // The terminal measures its font once, so the font has to be there first.
  await Promise.allSettled([document.fonts.load('12px "Commit Mono"'), document.fonts.load('700 12px "Commit Mono"')]);
  if (gone || !host.value) return;

  const terminal = new Terminal({
    theme,
    fontFamily: '"Commit Mono", ui-monospace, monospace',
    fontSize: 12,
    lineHeight: 1.35,
    scrollback: 5000,
    // For programs whose colours assume another background.
    minimumContrastRatio: 4.5,
    cursorStyle: "bar",
    cursorInactiveStyle: "none",
  });
  const fit = new FitAddon();
  terminal.loadAddon(fit);
  terminal.loadAddon(new WebLinksAddon((_, url) => void openUrl(url)));
  terminal.open(host.value);
  terminal.textarea?.setAttribute("aria-label", `${props.label} terminal`);
  cleanup.push(() => terminal.dispose());

  terminal.onResize(({ cols, rows }) => void resizeTerminal(props.id, cols, rows));
  fit.fit();
  const observer = new ResizeObserver(() => fit.fit());
  observer.observe(host.value);
  cleanup.push(() => observer.disconnect());

  // Replaying old output can contain queries that the terminal would answer,
  // so input counts only once the first batch has been drawn.
  let ready = false;
  terminal.onData((text) => ready && void writeInput(props.id, text));
  const detach = attachTerminal(props.id, (bytes) => {
    blank.value = false;
    terminal.write(bytes, () => (ready = true));
  });
  cleanup.push(() => void detach());

  clearView = () => {
    terminal.reset();
    blank.value = true;
  };
});

let clearView = () => {};
defineExpose({ clear: () => clearView() });

onBeforeUnmount(() => cleanup.reverse().forEach((run) => run()));
</script>

<template>
  <div class="terminal">
    <div ref="host" class="host"></div>
    <p v-if="blank">Output appears here while the project runs.</p>
  </div>
</template>

<style scoped>
.terminal {
  flex: 1;
  position: relative;
  min-height: 0;
  background: #17232f;
}

/* Out of the flow, so the terminal's own rows can never stretch the panel. */
.host {
  position: absolute;
  inset: 10px 4px 8px 14px;
  overflow: hidden;
}

p {
  position: absolute;
  inset: 12px 14px auto;
  margin: 0;
  color: #8295a6;
  pointer-events: none;
}

/* Black by default, which shines through at the edges on some displays. */
.host :deep(.xterm-viewport) {
  background: none;
}
</style>
