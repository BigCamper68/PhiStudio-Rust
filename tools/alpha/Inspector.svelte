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
  const rgb = $derived(
    note?.tint ? '#' + note.tint.map((n) => n.toString(16).padStart(2, '0')).join('') : '#ffeca0'
  );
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
{#snippet exact(label: string, key: string, value: string)}
  <label class="field"
    >{label}
    <input
      {value}
      maxlength="64"
      onkeydown={(e) => {
        if (e.key === 'Escape') e.currentTarget.value = value;
        if (e.key === 'Enter' || e.key === 'Escape') e.currentTarget.blur();
      }}
      onchange={(e) => {
        const raw = e.currentTarget.value;
        e.currentTarget.value = value;
        if (raw !== value) change({ [key]: raw });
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
          {:else if event.bezier}<span>Bezier</span>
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
        <details>
          <summary>Curve and links</summary>
          {@render field('Link group', 'link_group', event.linkGroup, 1)}
          {#if !event.custom}
            {#if !event.bezier}
              {@render field('Easing left', 'left', event.left, 0.05)}
              {@render field('Easing right', 'right', event.right, 0.05)}
            {/if}
            <div class="pair">
              <button onclick={() => open('Bezier')}>Edit Bezier</button>
              <button disabled={!event.bezier} onclick={() => change({ reset_bezier: true })}
                >Use preset</button
              >
            </div>
          {:else}<p>This event uses a protected custom curve.</p>{/if}
        </details>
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
            value={note.above === 1 ? 1 : 0}
            onchange={(e) => change({ above: Number(e.currentTarget.value) })}
          >
            <option value={1}>Above</option><option value={0}>Below</option></select
          ></label
        >
        <label class="link"
          ><input
            type="checkbox"
            checked={note.fake}
            onchange={(e) => change({ fake: e.currentTarget.checked })}
          />Fake</label
        >
        <details>
          <summary>Appearance and timing</summary>
          {@render field('Size', 'size', note.size, 0.1)}
          {@render field('Speed', 'speed', note.speed, 0.1)}
          {@render field('Alpha', 'alpha', note.alpha, 1)}
          {@render field('Visible time', 'visible', note.visible, 0.1)}
          {@render field('Y offset', 'offset', note.offset, 1)}
          {@render field('Judge area', 'area', note.area ?? 1, 0.01)}
          <label class="field"
            >Effect color<input
              type="color"
              value={rgb}
              onchange={(e) => {
                const v = e.currentTarget.value;
                change({ tint: [1, 3, 5].map((i) => parseInt(v.slice(i, i + 2), 16)) });
              }}
            /></label
          >
          <div class="pair">
            <button disabled={!note.tint} onclick={() => change({ reset_tint: true })}>Reset tint</button>
            <button disabled={note.area === null} onclick={() => change({ reset_area: true })}
              >Reset area</button
            >
          </div>
        </details>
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
      {#if event || note}
        <details>
          <summary>Exact beats</summary>
          {@render exact('Exact start', 'begin', (event ?? note)!.begin)}
          {#if event || note?.kind === 2}{@render exact('Exact end', 'finish', (event ?? note)!.finish)}{/if}
          <p>Decimal or whole:numerator/denominator, e.g. 3:1/7. Grid snapping is bypassed.</p>
        </details>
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
