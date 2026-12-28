<script setup>
import { ref, shallowRef, watchEffect } from "vue";
import { OpengridGrid } from "@casoon/opengrid/vue";

const props = defineProps({ provider: { type: Object, required: true } });

const SAVED = { sort: [{ field: "customer", direction: "asc" }] };
const GERMAN = { lang: "de", matchesOne: "{count} Treffer", matchesOther: "{count} Treffer" };
const view = ref({ sort: [{ field: "id", direction: "asc" }] });
const selected = ref(0);
const german = ref(false);
// Compared by identity, so not made reactive.
const source = shallowRef(props.provider);

/** Another provider and another view in one tick (issue #755); it counts what it is asked. */
function reopen() {
  window.__reopened = [];
  source.value = {
    execute(query, mode) {
      window.__reopened.push(query);
      return props.provider.execute(query, mode);
    },
  };
  view.value = SAVED;
}

// For the tests: what Vue holds.
watchEffect(() => {
  window.__view = view.value;
});
</script>

<template>
  <section>
    <p>
      <button type="button" @click="view = SAVED">Restore the saved view</button>
      <button type="button" @click="reopen">New provider, saved view</button>
      <button type="button" :aria-pressed="german" @click="german = !german">German</button>
    </p>
    <p id="selected">{{ selected }} rows selected</p>
    <OpengridGrid
      :provider="source"
      v-model:view="view"
      label="Orders"
      datasource="orders"
      columns="id,customer,country,amount,qty"
      :window-size="40"
      selection
      toolbar
      class="orders"
      :texts="german ? GERMAN : undefined"
      @selection-change="(detail) => (selected = detail.count)"
    />
  </section>
</template>
