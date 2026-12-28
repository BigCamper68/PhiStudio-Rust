<script lang="ts">
  import Icon from './Icon.svelte';
  import {
    channels,
    easings,
    fmt,
    kinds,
    type Note,
    type Interval,
    type Action,
    type ToolCommand,
  } from './model';
  let {
    note,
    event,
    channel,
    grid,
    lineName,
    tool,
    batchLabel,
    apply,
    open,
    commit,
    remove,
    clear,
    hide,
    focus,
    large,
    busy,
  }: {
    note: Note | undefined;
    event: Interval | undefined;
    channel: number;
    grid: number;
    lineName: string;
    tool: string;
    batchLabel: string;
    apply: (c: ToolCommand) => void;
    open: (name: string) => void;
    commit: (a: Action) => void;
    clear: () => void;
    remove: () => void;
    hide: () => void;
    focus: () => void;
    large: boolean;
    busy: boolean;
  } = $props();
  function change(patch: Record<string, unknown>) {
    if (note) commit({ op: 'edit', index: note.id, ...patch });
    else if (event) commit({ op: 'event', index: event.id, channel, ...patch });
  }
  const points = $derived(
    event?.samples
      .map((v, i) => [9 + (i / (event!.samples.length - 1)) * 202, 51 - (v / 10000) * 42].join(','))
      .join(' ')
  );
</script>

{#snippet field(label: string, key: string, value: number, step: number)}
  <label class="field"
    >{label}
    <input
      type="number"
      {step}
      value={fmt(value)}
      onkeydown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur();
        if (e.key === 'Escape') {
          e.currentTarget.value = fmt(value);
          e.currentTarget.blur();
        }
      }}
      onchange={(e) => {
        const v = e.currentTarget.valueAsNumber;
        e.currentTarget.value = fmt(value);
        if (Number.isFinite(v) && v !== value) change({ [key]: v });
      }}
    />
  </label>
{/snippet}
<aside>
  <div class="head">
    <button aria-label="Hide inspector" onclick={hide}><Icon name="left" /></button>
    {event ? 'Event properties' : note ? 'Note properties' : batchLabel ? 'Selection' : 'Placement'}
    <button aria-label="Resize inspector" onclick={focus}><Icon name={large ? 'restore' : 'detach'} /></button
    >
  </div>
  {#key event ? 'e' + channel + ':' + event.id : note ? 'n' + note.id : batchLabel}
    <div class="form" inert={busy}>
      <div class="focus">
        <span style:color="var(--hi)">{event ? channels[channel] : note ? kinds[note.kind - 1] : tool}</span>
        <div class="fill"></div>
        <small>{lineName}</small>
      </div>
      {#if event}
        {@render field('Start beat', 'beat', event.beat, 1 / grid)}
        {@render field('End beat', 'until', event.until, 1 / grid)}
        {@render field('Start value', 'start', event.start, 1)}
        {@render field('End value', 'end', event.end, 1)}
        <label class="link"
          ><input
            type="checkbox"
            checked={event.linked}
            onchange={(e) => change({ linked: e.currentTarget.checked })}
          />Link endpoints</label
        >
        <hr />
        <label class="field"
          >Easing
          {#if event.custom}<span>Custom</span>
          {:else}
            <select
              aria-label="Easing"
              value={event.easing}
              onchange={(e) => change({ easing: Number(e.currentTarget.value) })}
            >
              {#each easings as label, i}{#if i || channel === 4}<option value={i}>{label}</option
                  >{/if}{/each}
            </select>
          {/if}
        </label>
        <svg class="curve" viewBox="0 0 220 60" preserveAspectRatio="none" aria-label="Easing curve">
          <path d="M56 2v56M110 2v56M164 2v56M2 30h216" stroke="var(--edge)" stroke-width=".8" />
          <polyline {points} stroke="var(--hi)" fill="none" stroke-width="1.6" />
          {#each [0, event.samples.length - 1] as i}
            <circle cx={i ? 211 : 9} cy={51 - (event.samples[i] / 10000) * 42} r="2.3" fill="var(--fg)" />
          {/each}
        </svg>
      {:else if note}
        <label class="field"
          >Type<select
            aria-label="Type"
            value={note.kind}
            onchange={(e) => change({ kind: Number(e.currentTarget.value) })}
          >
            {#each kinds as k, i}<option value={i + 1}>{k}</option>{/each}
          </select></label
        >
        {@render field('Beat', 'beat', note.beat, 1 / grid)}
        {#if note.kind === 2}{@render field('Length', 'length', note.end - note.beat, 1 / grid)}{/if}
        {@render field('Position X', 'x', note.x, 25)}
        <label class="field"
          >Side<select
            aria-label="Side"
            value={note.above}
            onchange={(e) => change({ above: Number(e.currentTarget.value) })}
          >
            <option value={1}>Above</option><option value={2}>Below</option></select
          ></label
        >
      {:else if batchLabel}
        <p>{batchLabel} selected</p>
        <div class="pair">
          <button onclick={() => apply({ name: 'copy' })}>Copy</button>
          <button onclick={() => apply({ name: 'cut' })}>Cut</button>
          <button onclick={() => apply({ name: 'duplicate' })}>Duplicate</button>
          <button onclick={() => open('Tools')}>Tools…</button>
        </div>
      {:else}
        <p>
          {tool === 'Select'
            ? 'Select a note or interval to edit it. Drag empty space to scroll. Tap to seek.'
            : tool === 'Box'
              ? 'Drag across notes or events. Enable Add to extend the selection.'
              : tool === 'Erase'
                ? 'Tap or swipe across notes or intervals to erase in one step.'
                : tool === 'Event'
                  ? 'Drag upward in an event channel. Intervals on the same track cannot overlap.'
                  : tool === 'Hold'
                    ? 'Drag up or down to draw a hold. Select to resize either end.'
                    : 'Tap the note grid to place a ' + tool + '.'}
        </p>
        <p>Drag the ruler to scroll in time. Drag empty note space sideways to pan X.</p>
      {/if}
      {#if event || note || batchLabel}
        <div class="pair">
          <button onclick={clear}>Deselect</button><button onclick={remove}
            ><Icon name="trash" />Delete</button
          >
        </div>
      {/if}
    </div>
  {/key}
</aside>
