<script lang="ts">
  import { untrack } from 'svelte';
  import { fmt, type State, type Action } from './model';
  let {
    doc,
    line,
    beat,
    grid,
    send,
    activate,
  }: {
    doc: State;
    line: number;
    beat: number;
    grid: number;
    send: (a: Action) => void;
    activate: (line: number, at?: number) => void;
  } = $props();
  let page = $state('Lines'),
    index = $state(untrack(() => line));
  let properties = $state(untrack(() => structuredClone(doc.lines[line].properties)));
  let metadata = $state(untrack(() => structuredClone(doc.chart.metadata)));
  let newName = $state(untrack(() => 'Line ' + (doc.lines.length + 1))),
    count = $state(1);
  let group = $state(0),
    groupTitle = $state(untrack(() => doc.chart.groups?.[0] ?? '')),
    addTitle = $state('');
  let assigned = $state<number[]>(untrack(() => [line]));
  let bpmIndex = $state(-1),
    at = $state(untrack(() => Math.round(beat * grid) / grid)),
    tempo = $state(untrack(() => doc.chart.keys.at(-1)?.bpm ?? 150));
  let confirm = $state(''),
    destination = $state(untrack(() => line));
  const groups = $derived(doc.chart.groups ?? []);
  const entry = $derived(doc.lines[index]);
  function edit(name: string, fields: Record<string, unknown> = {}) {
    confirm = '';
    send({ op: 'manage', line: index, grid, edit: { name, ...fields } });
  }
  function changeLine(i: number) {
    index = destination = i;
    properties = structuredClone(doc.lines[index].properties);
    confirm = '';
  }
  function key(i: number) {
    bpmIndex = i;
    const k = doc.chart.keys.find((v) => v.index === i);
    at = k?.beat ?? Math.round(beat * grid) / grid;
    tempo = k?.bpm ?? doc.chart.keys.filter((v) => v.beat <= beat).at(-1)?.bpm ?? 150;
    confirm = '';
  }
  const attached = [
    ['pause', 'Pause'],
    ['combonumber', 'Combo number'],
    ['combo', 'Combo'],
    ['score', 'Score'],
    ['bar', 'Progress bar'],
    ['name', 'Chart name'],
    ['level', 'Level'],
  ];
</script>

<div class="toolhead">
  <select aria-label="Chart page" bind:value={page} onchange={() => (confirm = '')}>
    {#each ['Lines', 'Line properties', 'Groups', 'BPM', 'Metadata'] as p}<option>{p}</option>{/each}
  </select>
  <small>{doc.lines.length} {doc.lines.length === 1 ? 'line' : 'lines'} · Beat {fmt(beat)}</small>
</div>
{#if confirm}
  <p>
    {confirm === 'deleteLine'
      ? 'Delete L' + (index + 1) + ' and its notes and events?'
      : confirm === 'deleteBpm'
        ? 'Delete this BPM change?'
        : 'Delete group ' + groups[group] + '?'}
  </p>
  <div class="pair">
    <button onclick={() => (confirm = '')}>Cancel</button>
    <button
      onclick={() =>
        edit(
          confirm,
          confirm === 'deleteLine' ? {} : { index: confirm === 'deleteGroup' ? group : bpmIndex }
        )}>Confirm delete</button
    >
  </div>
{:else}
  {#if page === 'Lines' || page === 'Line properties'}
    <label class="field"
      >Judge line<select
        aria-label="Manage line"
        value={index}
        onchange={(e) => changeLine(Number(e.currentTarget.value))}
      >
        {#each doc.lines as item, i}<option value={i}>L{i + 1} · {item.name}</option>{/each}
      </select></label
    >
  {/if}
  {#if page === 'Lines'}
    <p>
      {entry.notes.length} notes · {entry.layers.flat(2).length} events · {groups[properties?.Group ?? 0] ??
        'Ungrouped'}
    </p>
    <div class="pair">
      <button onclick={() => activate(index)}>Go to line</button>
      <button disabled={!properties} onclick={() => (page = 'Line properties')}>Line properties…</button>
      <button disabled={doc.lines.length >= 128} onclick={() => edit('duplicateLine')}>Duplicate line</button>
      <button disabled={index === 0} onclick={() => (confirm = 'deleteLine')}>Delete line</button>
    </div>
    <label class="field"
      >Move to<select aria-label="Move to" bind:value={destination}>
        {#each doc.lines as item, i}<option value={i}>L{i + 1} · {item.name}</option>{/each}
      </select></label
    >
    <div class="pair">
      <button disabled={destination === index} onclick={() => edit('moveLine', { to: destination })}
        >Move line</button
      >
      <button disabled={doc.lines.length === 1} onclick={() => (page = 'Groups')}>Groups…</button>
    </div>
    <h3>Create</h3>
    <label class="field">New line name<input maxlength="120" bind:value={newName} /></label>
    <label class="field"
      >Number of lines<input type="number" min="1" max={128 - doc.lines.length} bind:value={count} /></label
    >
    <div class="pair">
      <button
        disabled={!newName.trim() || doc.lines.length >= 128}
        onclick={() => edit('addLine', { title: newName })}>Add line</button
      >
      <button
        disabled={!(count >= 1 && count <= 128 - doc.lines.length)}
        onclick={() => edit('addLines', { count })}>Add numbered lines</button
      >
    </div>
  {:else if page === 'Line properties'}
    {#if properties}
      <label class="field">Line name<input maxlength="120" bind:value={properties.Name} /></label>
      <label class="field"
        >Parent<select aria-label="Parent" bind:value={properties.father}>
          <option value={-1}>None</option>
          {#each doc.lines as item, i}<option value={i} disabled={i === index}>L{i + 1} · {item.name}</option
            >{/each}
        </select></label
      >
      <label class="field"
        >Line group<select aria-label="Line group" bind:value={properties.Group}>
          {#each groups as name, i}<option value={i}>{name}</option>{/each}
        </select></label
      >
      <label class="field">Z order<input type="number" bind:value={properties.zOrder} /></label>
      <label class="field"
        >BPM factor<input type="number" step=".1" bind:value={properties.bpmfactor} /></label
      >
      <label class="field">Anchor X<input type="number" step=".05" bind:value={properties.anchor[0]} /></label
      >
      <label class="field">Anchor Y<input type="number" step=".05" bind:value={properties.anchor[1]} /></label
      >
      <label class="field">Texture path<input bind:value={properties.Texture} /></label>
      <label class="field"
        >Attach UI<select aria-label="Attach UI" bind:value={properties.attachUI}>
          <option value={null}>None</option>
          {#each attached as [key, title]}<option value={key}>{title}</option>{/each}
        </select></label
      >
      <label class="track"
        ><input type="checkbox" bind:checked={properties.rotateWithFather} />Rotate with parent</label
      >
      <label class="track"
        ><input
          type="checkbox"
          checked={!!properties.isCover}
          onchange={(e) => {
            if (properties) properties.isCover = Number(e.currentTarget.checked);
          }}
        />Cover</label
      >
      <div class="pair">
        <button onclick={() => changeLine(index)}>Reset draft</button>
        <button class="primary" onclick={() => edit('properties', { properties })}>Apply line</button>
      </div>
    {:else}<p>Cannot read properties for this line.</p>{/if}
  {:else if page === 'Groups'}
    {#if groups.length}
      <label class="field"
        >Group<select
          aria-label="Group"
          value={group}
          onchange={(e) => {
            group = Number(e.currentTarget.value);
            groupTitle = groups[group];
          }}
        >
          {#each groups as name, i}<option value={i}>{name}</option>{/each}
        </select></label
      >
      <label class="field">Group name<input bind:value={groupTitle} maxlength="120" /></label>
      <div class="pair">
        <button
          disabled={groupTitle === groups[group]}
          onclick={() => edit('renameGroup', { index: group, title: groupTitle })}>Rename group</button
        >
        <button disabled={groups.length < 2} onclick={() => (confirm = 'deleteGroup')}>Delete group</button>
        <button disabled={group === 0} onclick={() => edit('moveGroup', { index: group, to: group - 1 })}
          >Move up</button
        >
        <button
          disabled={group >= groups.length - 1}
          onclick={() => edit('moveGroup', { index: group, to: group + 1 })}>Move down</button
        >
      </div>
      <label class="field">New group<input bind:value={addTitle} maxlength="120" /></label>
      <div class="pair">
        <button disabled={!addTitle.trim()} onclick={() => edit('addGroup', { title: addTitle })}
          >Add group</button
        >
        <button disabled={!assigned.length} onclick={() => edit('assignGroup', { lines: assigned, group })}
          >Assign selected lines</button
        >
      </div>
      {#each doc.lines as item, i}
        <label class="track"
          ><input type="checkbox" bind:group={assigned} value={i} />L{i + 1} · {item.name}<small
            >{groups[item.properties?.Group ?? 0]}</small
          ></label
        >
      {/each}
    {:else}<p>Cannot read line groups.</p>{/if}
  {:else if page === 'BPM'}
    <label class="field"
      >Tempo map<select
        aria-label="Tempo map"
        value={bpmIndex}
        onchange={(e) => key(Number(e.currentTarget.value))}
      >
        <option value={-1}>New change</option>
        {#each doc.chart.keys as k}<option value={k.index}>{fmt(k.beat)} · {fmt(k.bpm)} BPM</option>{/each}
      </select></label
    >
    <label class="field"
      >Change beat<input
        type="number"
        step={1 / grid}
        min="0"
        disabled={bpmIndex === doc.chart.keys[0].index}
        bind:value={at}
      /></label
    >
    <label class="field">New BPM<input type="number" step=".1" bind:value={tempo} /></label>
    <div class="pair">
      <button
        disabled={!(at >= 0 && tempo > 0)}
        class="primary"
        onclick={() => edit('bpm', { index: bpmIndex < 0 ? null : bpmIndex, beat: at, bpm: tempo })}
        >{bpmIndex < 0 ? 'Add BPM' : 'Update BPM'}</button
      >
      <button
        disabled={bpmIndex < 0 || bpmIndex === doc.chart.keys[0].index}
        onclick={() => (confirm = 'deleteBpm')}>Delete BPM</button
      >
      <button
        disabled={bpmIndex === doc.chart.keys[0].index}
        onclick={() => (at = Math.round(beat * grid) / grid)}>Use playhead</button
      >
      <button disabled={!(at >= 0)} onclick={() => activate(line, at)}>Go to beat</button>
    </div>
  {:else if page === 'Metadata'}
    <label class="field">Song name<input bind:value={metadata.name} /></label>
    <label class="field">Level<input bind:value={metadata.level} /></label>
    <label class="field">Composer<input bind:value={metadata.composer} /></label>
    <label class="field">Charter<input bind:value={metadata.charter} /></label>
    <label class="field">Illustrator<input bind:value={metadata.illustrator} /></label>
    <label class="field">Offset (ms)<input type="number" bind:value={metadata.offset_ms} /></label>
    <label class="field"
      >Background dim<input
        type="number"
        step=".05"
        min="0"
        max="1"
        bind:value={metadata.background_dim}
      /></label
    >
    <label class="field"
      >Aspect ratio<input
        type="number"
        step=".01"
        placeholder="Auto"
        bind:value={metadata.aspect_ratio}
      /></label
    >
    <label class="track"
      ><input type="checkbox" bind:checked={metadata.force_aspect_ratio} />Force aspect ratio</label
    >
    <div class="pair">
      <button onclick={() => (metadata = structuredClone(doc.chart.metadata))}>Reset draft</button>
      <button class="primary" onclick={() => edit('metadata', { metadata })}>Apply metadata</button>
    </div>
  {/if}
{/if}
