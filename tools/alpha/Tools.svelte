<script lang="ts">
  import { untrack } from 'svelte';
  import {
    describe,
    fmt,
    kinds,
    easings,
    type Action,
    type ToolCommand,
    type State,
    type Group,
  } from './model';
  let {
    edit,
    doc,
    marked,
    beat,
    grid,
    line,
    layer,
    camera,
    apply,
    selectScope,
    close,
    clear,
    act,
  }: {
    edit: boolean;
    doc: State;
    marked: Group;
    beat: number;
    grid: number;
    line: number;
    layer: number;
    camera: number;
    apply: (c: ToolCommand) => void;
    selectScope: (s: string) => void;
    close: () => void;
    clear: () => void;
    act: (a: Action) => void;
  } = $props();
  const notes = $derived(marked.notes.length),
    events = $derived(marked.events.length),
    any = $derived(notes + events > 0);
  const pages = $derived(
    edit
      ? ['Quick edits', 'Paste options', 'Selection']
      : [
          'Overview',
          'Selection',
          'Transform',
          'Arrange',
          'Notes',
          'Events',
          'Batch values',
          'Repeat',
          'Relocate',
        ]
  );
  let page = $state(untrack(() => pages[0])),
    slot = $state(0);
  let center = $state(0),
    x = $state(0),
    beats = $state(0),
    scale = $state(1),
    numerator = $state(2),
    denominator = $state(1);
  let start = $state(-540),
    end = $state(540),
    kind = $state(1),
    length = $state(1),
    easing = $state(1),
    parts = $state(2);
  let count = $state(1),
    spacing = $state(4),
    step = $state(2);
  let destination = $state(untrack(() => line)),
    track = $state(untrack(() => layer));
  let field = $state(untrack(() => (events && !notes ? 'EventBoth' : 'X'))),
    mode = $state('Set'),
    values = $state('0');
  const fields = {
    X: 'Position X',
    Size: 'Size',
    Speed: 'Speed',
    Alpha: 'Alpha',
    VisibleTime: 'Visible time',
    YOffset: 'Y offset',
    EventStart: 'Start value',
    EventEnd: 'End value',
    EventBoth: 'Both values',
    EventEasing: 'Easing ID',
    ChainEventValues: 'Chain values',
    LinkGroup: 'Link group',
  };
  const profile = $derived(
    values.trim()
      ? values
          .trim()
          .split(/[\s,]+/)
          .map(Number)
      : []
  );
  const valid = $derived(profile.length > 0 && profile.every(Number.isFinite));
  function paste(mirrored = false, original = false) {
    apply({ name: 'paste', slot, beat, original, mirrored });
  }
  function selectTool(name: string) {
    page = name;
  }
</script>

<div class="toolhead">
  <select aria-label="Tool page" bind:value={page}>
    {#each pages as p}<option>{p}</option>{/each}
  </select>
  <small>{describe(marked) || 'No selection'}</small>
</div>
{#if page === 'Quick edits'}
  <div class="pair">
    <button disabled={!any} onclick={() => apply({ name: 'copy' })}>Copy</button>
    <button disabled={!doc.clipboard.length} onclick={() => paste()}>Paste at cursor</button>
    <button disabled={!any} onclick={() => apply({ name: 'cut' })}>Cut</button>
    <button disabled={!any} onclick={() => apply({ name: 'duplicate' })}>Duplicate</button>
    <button disabled={!doc.undo} onclick={() => act({ op: 'undo' })}>Undo</button>
    <button disabled={!doc.redo} onclick={() => act({ op: 'redo' })}>Redo</button>
    <button disabled={!any} onclick={clear}>Deselect</button>
    <button disabled={!any} onclick={() => apply({ name: 'delete' })}>Delete</button>
    <button onclick={() => selectTool('Selection')}>Selection…</button>
    <button disabled={!doc.clipboard.length} onclick={() => selectTool('Paste options')}
      >Paste options…</button
    >
  </div>
{:else if page === 'Paste options'}
  {#if doc.clipboard.length}
    <label class="field"
      >Clipboard history
      <select aria-label="Clipboard history" bind:value={slot}>
        {#each doc.clipboard as clip, i}
          <option value={i}>{i + 1} · {clip.notes} notes · {clip.events} events</option>
        {/each}
      </select>
    </label>
    <p>Source {fmt(doc.clipboard[slot].first)} – {fmt(doc.clipboard[slot].last)} · Cursor {fmt(beat)}</p>
    <div class="pair">
      <button onclick={() => paste()}>Paste at cursor</button>
      <button onclick={() => paste(true)}>Paste mirrored</button>
      <button onclick={() => paste(false, true)}>Paste at original time</button>
      <button onclick={close}>Cancel</button>
    </div>
  {:else}<p>Copy or cut a selection first.</p>{/if}
{:else if page === 'Overview'}
  <div class="pair">
    <button disabled={!doc.lines[line].notes.length} onclick={() => selectScope('notes')}
      >Select all notes</button
    >
    <button disabled={!any} onclick={() => apply({ name: 'mirror', center: 0 })}>Mirror X</button>
    <button disabled={!any} onclick={() => apply({ name: 'quantize' })}>Quantize 1/{grid}</button>
    <button disabled={!notes} onclick={() => apply({ name: 'flip' })}>Flip side</button>
  </div>
  <h3>Place at playhead · {fmt(beat)} · X {camera}</h3>
  <div class="pair">
    {#each kinds as k, i}
      <button onclick={() => act({ op: 'add', beat, kind: i + 1, x: camera })}>Add {k}</button>
    {/each}
  </div>
{:else if page === 'Selection'}
  <div class="pair">
    <button onclick={() => selectScope('notes')}>Select all notes</button>
    <button onclick={() => selectScope('events')}>Select all events</button>
    <button onclick={() => selectScope('both')}>Notes and events</button>
    <button onclick={() => selectScope('invert')}>Invert selection</button>
  </div>
  <p>Active line and visible event tracks in layer {layer}.</p>
  <label class="field">Keep every Nth<input type="number" min="1" step="1" bind:value={step} /></label>
  <div class="pair">
    <button disabled={!any || !(step >= 1)} onclick={() => apply({ name: 'thin', step })}
      >Thin selection</button
    >
    <button disabled={!any} onclick={clear}>Clear selection</button>
  </div>
{:else if page === 'Transform'}
  <label class="field">Shift beats<input type="number" step={1 / grid} bind:value={beats} /></label>
  <label class="field">Shift X<input type="number" bind:value={x} /></label>
  <div class="pair">
    <button disabled={!any} onclick={() => apply({ name: 'shift', beats, x })}>Shift selection</button>
    <button disabled={!any} onclick={() => apply({ name: 'reverse' })}>Reverse time</button>
  </div>
  <label class="field">Time numerator<input type="number" min="1" bind:value={numerator} /></label>
  <label class="field">Time denominator<input type="number" min="1" bind:value={denominator} /></label>
  <div class="pair">
    <button
      disabled={!any || !(numerator > 0 && denominator > 0)}
      onclick={() => apply({ name: 'scaleTime', numerator, denominator })}>Scale time</button
    >
    <button disabled={!any} onclick={() => apply({ name: 'quantize' })}>Quantize 1/{grid}</button>
  </div>
{:else if page === 'Arrange'}
  <label class="field">Center X<input type="number" bind:value={center} /></label>
  <label class="field">Scale factor<input type="number" step="0.1" bind:value={scale} /></label>
  <div class="pair">
    <button disabled={!any} onclick={() => apply({ name: 'mirror', center })}>Mirror X</button>
    <button disabled={!notes} onclick={() => apply({ name: 'scaleX', anchor: center, factor: scale })}
      >Scale X</button
    >
  </div>
  <label class="field">From X<input type="number" bind:value={start} /></label>
  <label class="field">To X<input type="number" bind:value={end} /></label>
  <div class="pair">
    <button disabled={!notes} onclick={() => apply({ name: 'arrange', from: start, to: end })}
      >Arrange X</button
    >
    <button disabled={!any} onclick={() => apply({ name: 'align' })}>Align time</button>
  </div>
{:else if page === 'Notes'}
  <label class="field"
    >Note type<select aria-label="Note type" bind:value={kind}
      >{#each kinds as k, i}<option value={i + 1}>{k}</option>{/each}</select
    ></label
  >
  {#if kind === 2}<label class="field"
      >Hold length<input type="number" min={1 / grid} step={1 / grid} bind:value={length} /></label
    >{/if}
  <div class="pair">
    <button disabled={!notes} onclick={() => apply({ name: 'type', kind, length })}>Change type</button>
    <button disabled={!notes} onclick={() => apply({ name: 'deduplicate' })}>Remove duplicates</button>
    <button disabled={!notes} onclick={() => apply({ name: 'side', side: 1 })}>Above</button>
    <button disabled={!notes} onclick={() => apply({ name: 'side', side: 2 })}>Below</button>
    <button disabled={!notes} onclick={() => apply({ name: 'fake', fake: true })}>Make fake</button>
    <button disabled={!notes} onclick={() => apply({ name: 'fake', fake: false })}>Make real</button>
  </div>
{:else if page === 'Events'}
  <label class="field"
    >Easing<select aria-label="Batch easing" bind:value={easing}
      >{#each easings as k, i}{#if i}<option value={i}>{k}</option>{/if}{/each}</select
    ></label
  >
  <div class="pair">
    <button disabled={!events} onclick={() => apply({ name: 'easing', easing })}>Apply easing</button>
    <button disabled={!events} onclick={() => apply({ name: 'reverseValues' })}>Reverse values</button>
  </div>
  <label class="field">Equal parts<input type="number" min="2" max="256" bind:value={parts} /></label>
  <div class="pair">
    <button disabled={!events} onclick={() => apply({ name: 'subdivide', parts })}>Subdivide</button>
    <button disabled={!events} onclick={() => apply({ name: 'split', beat })}>Split at cursor</button>
    <button disabled={events < 2} onclick={() => apply({ name: 'join' })}>Join linear events</button>
    <button disabled={events < 2} onclick={() => apply({ name: 'connect' })}>Connect values</button>
  </div>
{:else if page === 'Batch values'}
  <label class="field"
    >Property<select aria-label="Batch property" bind:value={field}>
      {#each Object.entries(fields) as [key, title]}<option value={key}>{title}</option>{/each}
    </select></label
  >
  <label class="field"
    >Operation<select aria-label="Value operation" bind:value={mode}>
      {#each ['Set', 'Add', 'Multiply', 'Min', 'Max'] as m}<option>{m}</option>{/each}
    </select></label
  >
  <label class="field">Values<input bind:value={values} maxlength="2048" /></label>
  <p>Enter one number or a sequence separated by spaces. Values repeat in time order.</p>
  <div class="pair">
    <button disabled={!any || !valid} onclick={() => apply({ name: 'values', field, mode, values: profile })}
      >Apply values</button
    >
    <button onclick={close}>Cancel</button>
  </div>
{:else if page === 'Repeat'}
  <label class="field">Copies<input type="number" min="1" bind:value={count} /></label>
  <label class="field"
    >Spacing in beats<input type="number" min={1 / grid} step={1 / grid} bind:value={spacing} /></label
  >
  <div class="pair">
    <button
      disabled={!any || !(count >= 1 && spacing > 0)}
      onclick={() => apply({ name: 'repeat', count, spacing })}>Repeat selection</button
    >
    <button onclick={close}>Cancel</button>
  </div>
{:else if page === 'Relocate'}
  <label class="field"
    >Destination<select aria-label="Destination" bind:value={destination}>
      {#each doc.lines as item, i}<option value={i}>L{i + 1} · {item.name}</option>{/each}
    </select></label
  >
  <label class="field"
    >Event layer<select aria-label="Destination layer" bind:value={track}>
      {#each [0, 1, 2, 3] as i}<option value={i}>Layer {i}</option>{/each}
    </select></label
  >
  <div class="pair">
    <button disabled={!any} onclick={() => apply({ name: 'relocate', destination, track, copy: false })}
      >Move to line</button
    >
    <button disabled={!any} onclick={() => apply({ name: 'relocate', destination, track, copy: true })}
      >Copy to line</button
    >
  </div>
{/if}
