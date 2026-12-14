<script lang="ts">
  import type { Library, PlayerAccount, Score } from './model';
  import {
    accountIdFromInput,
    distinctNames,
    indexImportedNames,
    listManualLinks,
    previewLink,
    removeManualLink,
    saveManualLink,
  } from './accountLinks';

  let {
    accounts,
    scores,
    disabled,
    onLibrary,
    onRefresh,
  }: {
    accounts: PlayerAccount[];
    scores: Score[];
    disabled: boolean;
    onLibrary: (library: Library) => void;
    onRefresh: (id: number) => Promise<void> | void;
  } = $props();

  let expanded = $state(false);
  let links = $state.raw<PlayerAccount[] | null>(null);
  let loading = $state(false);
  let pending = $state(false);
  let error = $state('');
  let feedback = $state('');
  let confirmRemoval = $state<number | null>(null);
  let undo = $state.raw<{ id: number; previous?: PlayerAccount } | null>(null);
  let editing = $state<'new' | number | null>(null);
  let idInput = $state('');
  let nameInput = $state('');
  let aliasesInput = $state('');

  const manualById = $derived(new Map(links?.map((link) => [link.id, link])));
  const knownAccounts = $derived(
    [...accounts].sort((a, b) => a.name.localeCompare(b.name) || a.id - b.id),
  );
  const accountId = $derived(accountIdFromInput(idInput));
  const knownAccount = $derived(knownAccounts.find((a) => a.id === accountId));
  const existingLink = $derived(accountId === null ? undefined : manualById.get(accountId));
  const draft = $derived({
    id: accountId ?? 0,
    name: nameInput.trim(),
    aliases: distinctNames(aliasesInput.split(/[,\n]+/), nameInput),
  });
  const draftNames = $derived(new Set([draft.name, ...draft.aliases].map((v) => v.toLowerCase())));
  const removedNames = $derived(
    existingLink
      ? distinctNames([existingLink.name, ...existingLink.aliases]).filter(
          (name) => !draftNames.has(name.toLowerCase()),
        )
      : [],
  );
  const namedScores = $derived(indexImportedNames(expanded && editing !== null ? scores : []));
  const preview = $derived(editing === null ? [] : previewLink(draft, namedScores, knownAccounts));
  const unlinkedNames = $derived(
    [...namedScores.values()]
      .filter((entry) => entry.unlinked > 0 && entry.name)
      .sort((a, b) => b.unlinked - a.unlinked || a.name.localeCompare(b.name))
      .slice(0, 100),
  );
  const automaticNames = $derived(
    knownAccount
      ? distinctNames([knownAccount.name, ...knownAccount.aliases]).filter(
          (other) =>
            ![existingLink?.name, ...(existingLink?.aliases ?? [])].some(
              (manual) => manual?.trim().toLowerCase() === other.toLowerCase(),
            ),
        )
      : [],
  );
  const blocked = $derived(disabled || pending);

  async function loadLinks() {
    if (disabled || loading || links !== null) return;
    error = '';
    loading = true;
    try {
      links = await listManualLinks();
    } catch (reason) {
      error = String(reason);
    } finally {
      loading = false;
    }
  }

  function startEdit(link?: PlayerAccount, from?: PlayerAccount) {
    editing = link?.id ?? 'new';
    idInput = String((link ?? from)?.id ?? '');
    nameInput = (link ?? from)?.name ?? '';
    aliasesInput = link ? distinctNames(link.aliases, link.name).join(', ') : '';
    confirmRemoval = null;
    error = '';
  }

  function focusForm(form: HTMLFormElement) {
    form.focus();
  }

  function chooseKnown(id: number | null) {
    const linked = id === null ? undefined : manualById.get(id);
    const known = knownAccounts.find((a) => a.id === id);
    startEdit(linked, known);
  }

  async function update(id: number, next: PlayerAccount | undefined, restoring = false) {
    if (blocked || links === null) return;
    const previous = manualById.get(id);
    pending = true;
    error = '';
    try {
      const library = await (next ? saveManualLink(next) : removeManualLink(id));
      links = links.filter((link) => link.id !== id);
      if (next) links = [...links, next].sort((a, b) => a.id - b.id);
      undo = restoring ? null : { id, previous };
      editing = null;
      confirmRemoval = null;
      feedback = restoring
        ? 'Previous links restored.'
        : next
          ? 'Account link saved.'
          : 'Manual link removed. Imported and profile names may still be grouped.';
      onLibrary(library);
    } catch (reason) {
      error = String(reason);
    } finally {
      pending = false;
    }
  }

  async function refreshProfile(id: number) {
    if (blocked) return;
    pending = true;
    error = '';
    try {
      await onRefresh(id);
    } catch (reason) {
      error = String(reason);
    } finally {
      pending = false;
    }
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (
      accountId === null ||
      !draft.name ||
      draft.aliases.length > 64 ||
      (editing === 'new' && existingLink)
    )
      return;
    void update(accountId, draft);
  }
</script>

<details
  class="account-links"
  ontoggle={(event) => {
    expanded = event.currentTarget.open;
    if (expanded) void loadLinks();
  }}
>
  <summary>
    <span>Account links</span>
    <small>Changed your osu! username? Link previous names here to see your plays together.</small>
  </summary>
  <p>
    Review matching plays before saving. Pinned retries follow their original scores, and saved name
    searches follow a link when all matching plays belong to one account.
  </p>
  {#if loading}
    <p role="status">Loading account links…</p>
  {:else if links === null && !disabled}
    <button class="button small" onclick={loadLinks}
      >{error ? 'Retry loading links' : 'Load account links'}</button
    >
  {:else if links !== null}
    {#if links.length}
      <ul class="links">
        {#each links as link (link.id)}
          {@const aliases = distinctNames(link.aliases, link.name)}
          <li>
            <strong>{link.name}</strong> <span class="muted">ID {link.id}</span>
            <p>{aliases.length ? aliases.join(', ') : 'No previous names added manually'}</p>
            {#if confirmRemoval === link.id}
              <div class="confirmation" role="group" aria-label={`Remove link for ${link.name}`}>
                <p>
                  Remove this manual link? History tied to an imported ID or a profile name may stay
                  grouped.
                </p>
                <button
                  class="button small"
                  disabled={blocked}
                  onclick={() => update(link.id, undefined)}>Remove link</button
                >
                <button
                  class="button small"
                  disabled={blocked}
                  onclick={() => (confirmRemoval = null)}>Keep link</button
                >
              </div>
            {:else}
              <div class="setting-actions">
                <button
                  class="text-button"
                  disabled={blocked}
                  aria-label={`Edit account link for ${link.name}`}
                  onclick={() => startEdit(link)}>Edit</button
                >
                <button
                  class="text-button"
                  disabled={blocked}
                  aria-label={`Remove account link for ${link.name}`}
                  onclick={() => {
                    editing = null;
                    confirmRemoval = link.id;
                  }}>Remove</button
                >
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      <p>
        No manual links saved. Explorer can still match names using imported accounts and cached
        profiles.
      </p>
    {/if}
    {#if editing === null}
      <button class="button small" disabled={blocked} onclick={() => startEdit()}
        >Add account link</button
      >
    {:else}
      <form {@attach focusForm} tabindex="-1" onsubmit={submit}>
        <h3>{editing === 'new' ? 'Add account link' : 'Edit account link'}</h3>
        {#if editing === 'new' && knownAccounts.length}
          <label class="form-label">
            Use an imported or previously looked-up account
            <select
              value={knownAccount?.id ?? ''}
              disabled={blocked}
              onchange={(event) => chooseKnown(accountIdFromInput(event.currentTarget.value))}
            >
              <option value="">Enter account details below</option>
              {#each knownAccounts as account (account.id)}
                <option value={account.id}>{account.name} · {account.id}</option>
              {/each}
            </select>
          </label>
        {/if}
        <div class="fields">
          <label class="form-label">
            Account ID or osu! profile link
            <input
              bind:value={idInput}
              aria-invalid={!!idInput.trim() && accountId === null}
              readonly={editing !== 'new'}
              disabled={blocked}
              required
              placeholder="https://osu.ppy.sh/users/12345"
            />
          </label>
          <label class="form-label">
            Current username
            <input
              bind:value={nameInput}
              disabled={blocked}
              required
              maxlength="128"
              placeholder="Your current osu! username"
            />
          </label>
        </div>
        {#if idInput.trim() && accountId === null}
          <p>Enter the numeric account ID or a link like osu.ppy.sh/users/12345.</p>
        {/if}
        <label class="form-label">
          Previous usernames you want to link
          <textarea
            bind:value={aliasesInput}
            disabled={blocked}
            rows="2"
            placeholder="Separate names with commas or new lines"></textarea>
        </label>
        {#if unlinkedNames.length}
          <label class="form-label">
            Add a name from unlinked scores
            <select
              value=""
              disabled={blocked}
              onchange={(event) => {
                if (event.currentTarget.value) {
                  aliasesInput = distinctNames(
                    [...draft.aliases, event.currentTarget.value],
                    draft.name,
                  ).join(', ');
                }
                event.currentTarget.value = '';
              }}
            >
              <option value="">Choose a name</option>
              {#each unlinkedNames as entry (entry.name)}
                <option value={entry.name}
                  >{entry.name} · {entry.unlinked.toLocaleString()} plays</option
                >
              {/each}
            </select>
          </label>
        {/if}
        {#if automaticNames.length}
          <p>
            <strong>Already known from imports or profiles</strong> · {automaticNames.join(', ')}
          </p>
        {/if}
        {#if preview.length}
          <div class="link-preview">
            <h4>Matching scores in this library</h4>
            <ul>
              {#each preview as row (row.name)}
                <li>
                  <strong>{row.name}</strong>
                  {#if row.matching === 0}
                    <span>No plays with this name yet</span>
                  {:else}
                    <span
                      >{row.matching.toLocaleString()} total · {row.unlinked.toLocaleString()} unlinked{#if row.linkedHere}
                        · {row.linkedHere.toLocaleString()} on this account{/if}</span
                    >
                  {/if}
                  {#if row.otherAccounts.length}
                    <span class="overlap"
                      >Also associated with {row.otherAccounts
                        .map((a) => `${a.name} (ID ${a.id})`)
                        .join(', ')}.</span
                    >
                  {/if}
                </li>
              {/each}
            </ul>
            {#if removedNames.length}
              <p><strong>Remove from this manual link</strong> · {removedNames.join(', ')}</p>
            {/if}
            <p>
              Verified account IDs take precedence. Plays may stay unlinked when a name is shared or
              the play predates the account.
            </p>
          </div>
        {/if}
        {#if editing === 'new' && existingLink}
          <p>
            There is already a manual link for this ID.
            <button
              type="button"
              class="text-button"
              disabled={blocked}
              onclick={() => startEdit(existingLink)}>Edit existing link</button
            >
          </p>
        {/if}
        <div class="setting-actions">
          <button
            class="button primary small"
            type="submit"
            disabled={blocked ||
              accountId === null ||
              !draft.name ||
              draft.aliases.length > 64 ||
              (editing === 'new' && !!existingLink)}>{pending ? 'Updating…' : 'Save link'}</button
          >
          {#if knownAccount && accountId !== null}
            <button
              type="button"
              class="text-button"
              disabled={blocked}
              onclick={() => accountId !== null && refreshProfile(accountId)}
              >Refresh public profile</button
            >
          {/if}
          <button
            type="button"
            class="text-button"
            disabled={blocked}
            onclick={() => (editing = null)}>Cancel</button
          >
        </div>
      </form>
    {/if}
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
  {#if feedback}
    <div class="setting-actions">
      <span class="muted" role="status">{feedback}</span>
      {#if undo}
        {@const previous = undo}
        <button
          class="text-button"
          disabled={blocked}
          onclick={() => update(previous.id, previous.previous, true)}>Undo link change</button
        >
      {/if}
    </div>
  {/if}
</details>

<style>
  details {
    border-top: 1px solid var(--border);
    margin-top: 14px;
    padding-top: 12px;
  }
  summary {
    cursor: pointer;
    font-weight: 650;
  }
  summary small {
    display: block;
    margin: 5px 0 0 15px;
    font-size: 0.8rem;
    line-height: 1.45;
    color: var(--muted);
    font-weight: normal;
  }
  .links,
  .link-preview ul {
    list-style: none;
    padding: 0;
    margin: 0 0 10px;
  }
  .links li {
    border-bottom: 1px solid var(--border);
    padding: 8px 0 10px;
    overflow-wrap: anywhere;
  }
  .links p,
  .link-preview p {
    margin: 4px 0 6px;
  }
  form,
  .link-preview {
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 12px;
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 160px), 1fr));
    gap: 8px;
  }
  h3,
  h4 {
    margin: 0 0 8px;
    font-size: 0.95rem;
  }
  label {
    display: grid;
    gap: 5px;
    margin: 8px 0;
  }
  input,
  select,
  textarea {
    min-width: 0;
    width: 100%;
  }
  textarea {
    background: var(--input);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 7px;
    resize: vertical;
    padding: 8px 10px;
    font: inherit;
  }
  .link-preview li {
    display: grid;
    gap: 4px;
    grid-template-columns: minmax(0, 1fr) auto;
    font-size: 0.82rem;
    padding: 4px 0;
    overflow-wrap: anywhere;
  }
  .link-preview li span {
    color: var(--muted);
  }
  .overlap {
    grid-column: 1 / -1;
  }
</style>
