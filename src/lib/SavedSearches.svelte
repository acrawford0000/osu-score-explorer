<script lang="ts">
  import { defaultFilters, type Filters } from './model';
  import { Bookmark, Trash2 } from '@lucide/svelte';
  let {
    filters = $bindable(),
    sample,
    onLoad,
  }: { filters: Filters; sample: boolean; onLoad: () => void } = $props();
  type Saved = { name: string; filters: Filters };
  const key = $derived(sample ? 'sx-searches-sample' : 'sx-searches');
  function load(key: string): Saved[] {
    try {
      const data = JSON.parse(localStorage.getItem(key) ?? '[]');
      return Array.isArray(data) ? data.filter((item) => item?.name && item.filters) : [];
    } catch {
      return [];
    }
  }
  let saved = $state<Saved[]>([]),
    name = $state(''),
    editing = $state(false),
    note = $state(''),
    removed = $state<Saved | null>(null);
  $effect(() => {
    saved = load(key);
    name = '';
    editing = false;
    note = '';
    removed = null;
  });
  function update(next: Saved[], message: string) {
    try {
      localStorage.setItem(key, JSON.stringify(next));
      saved = next;
      note = message;
      return true;
    } catch {
      note = 'Could not save changes. Local storage is full or unavailable.';
      return false;
    }
  }
  let exists = $derived(saved.some((s) => s.name === name.trim()));
  function save() {
    if (!name.trim()) return;
    const item = { name: name.trim(), filters: $state.snapshot(filters) };
    if (
      update(
        [...saved.filter((s) => s.name !== item.name), item],
        `Saved “${item.name}”. Results update with your library.`,
      )
    ) {
      editing = false;
      name = '';
      removed = null;
    }
  }
</script>

<div class="searches">
  {#if saved.length}<select
      aria-label="Saved searches"
      onchange={(e) => {
        const item = saved.find((s) => s.name === e.currentTarget.value);
        e.currentTarget.value = '';
        if (!item) return;
        filters = { ...defaultFilters, ...structuredClone($state.snapshot(item.filters)) };
        onLoad();
        note = 'Loaded “' + item.name + '”';
        name = item.name;
        removed = null;
      }}
      ><option value="">Saved searches ({saved.length})</option>{#each saved as item}<option
          value={item.name}>{item.name}</option
        >{/each}</select
    >{/if}
  <button
    class="text-button"
    aria-expanded={editing}
    onclick={() => {
      editing = !editing;
      note = '';
    }}><Bookmark size={14} />{editing ? 'Close' : 'Save search'}</button
  >
  {#if editing}
    <form
      onsubmit={(e) => {
        e.preventDefault();
        save();
      }}
    >
      <input
        bind:value={name}
        aria-label="Search name"
        placeholder="Name this search"
        maxlength="80"
        list="known-searches"
      />
      <datalist id="known-searches"
        >{#each saved as item}<option value={item.name}></option>{/each}</datalist
      >
      <button class="button small" disabled={!name.trim()}
        >{exists ? 'Update search' : 'Save'}</button
      >
      {#if exists}<button
          type="button"
          class="text-button"
          onclick={() => {
            const target = saved.find((s) => s.name === name.trim())!;
            if (
              update(
                saved.filter((s) => s !== target),
                'Search deleted.',
              )
            ) {
              removed = target;
              name = '';
            }
          }}><Trash2 size={14} /> Delete</button
        >{/if}
    </form>
  {/if}
  {#if note}<span class="muted" role="status">{note}</span>{/if}
  {#if removed}<button
      class="text-button"
      onclick={() => {
        if (removed && update([...saved, removed], 'Search restored.')) removed = null;
      }}>Undo</button
    >{/if}
</div>

<style>
  .searches,
  form {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    font-size: 12px;
  }
  .searches select,
  .searches input {
    max-width: 220px;
    height: 34px;
    font-size: 12px;
  }
  .text-button {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
</style>
