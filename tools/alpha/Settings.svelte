<script lang="ts">
  import { fmt, kinds, type Controls } from './model';
  let { editor = $bindable(), page }: { editor: Controls; page: string } = $props();
  const preview = [
    ['hud', 'Show HUD'],
    ['accuracy', 'Accuracy'],
    ['particles', 'Particles'],
    ['doubleHint', 'Double hints'],
    ['mark', 'Line number'],
    ['highlight', 'Highlight line'],
    ['shaders', 'Chart effects'],
  ] as const;
  const lines = [
    ['x', 'Position X'],
    ['y', 'Position Y'],
    ['rotation', 'Rotation'],
    ['alpha', 'Alpha'],
    ['speed', 'Speed'],
  ] as const;
  const notes = [
    ['size', 'Size'],
    ['speed', 'Speed'],
    ['alpha', 'Alpha'],
    ['visible_time', 'Visible time'],
    ['y_offset', 'Offset Y'],
  ] as const;
  function value(e: Event, prev: number, lo = -1e9, hi = 1e9, integer = false) {
    const input = e.currentTarget as HTMLInputElement;
    let next = Number.isFinite(input.valueAsNumber) ? Math.max(lo, Math.min(hi, input.valueAsNumber)) : prev;
    if (integer) next = Math.round(next);
    input.value = String(next);
    return next;
  }
</script>

{#if page === 'Preview settings'}
  <label class="field"
    >Note scale {fmt(editor.scale)}×<input
      aria-label="Note scale"
      type="range"
      min="0.8"
      max="1.2"
      step="0.01"
      bind:value={editor.scale}
    /></label
  >
  <label class="field"
    >HUD style<select bind:value={editor.style}
      ><option value="phira">Phira</option><option value="phigros">Phigros</option></select
    ></label
  >
  <label class="field"
    >Combo label<select bind:value={editor.combo}
      ><option value="autoplay">Autoplay</option><option value="combo">Combo</option><option value="record"
        >Record</option
      ></select
    ></label
  >
  <div class="pair">
    {#each preview as [key, label]}<label class="track"
        ><input type="checkbox" bind:checked={editor[key]} />{label}</label
      >{/each}
  </div>
{:else if page === 'Grid'}
  <label class="field"
    >Note width {editor.width}<input
      aria-label="Note width"
      type="range"
      min="24"
      max="90"
      bind:value={editor.width}
    /></label
  >
  <div class="pair">
    <label class="track"><input type="checkbox" bind:checked={editor.minor} />Subdivisions</label>
    <label class="track"><input type="checkbox" bind:checked={editor.labels} />Beat numbers</label>
  </div>
{:else if page === 'Audio'}
  <details>
    <summary>Hitsound delay · ms</summary>
    {#each kinds as name, i}
      <label class="field"
        >{name}<input
          aria-label={name + ' delay'}
          type="number"
          step="any"
          min="-200"
          max="200"
          value={editor.delays[i]}
          onchange={(e) => (editor.delays[i] = value(e, editor.delays[i], -200, 200))}
        /></label
      >
    {/each}
  </details>
{:else if page === 'Creation defaults'}
  <p>Only new notes and lines use these values. Copies keep their source properties.</p>
  <details open>
    <summary>New notes</summary>
    <label class="field"
      >Side<select bind:value={editor.note.above}
        ><option value={1}>Above</option><option value={0}>Below</option></select
      ></label
    >
    <label class="track"
      ><input
        type="checkbox"
        checked={!!editor.note.is_fake}
        onchange={(e) => (editor.note.is_fake = Number(e.currentTarget.checked))}
      />Fake</label
    >
    {#each notes as [key, label]}
      <label class="field"
        >{label}<input
          aria-label={'New note ' + label}
          type="number"
          step="any"
          value={editor.note[key]}
          onchange={(e) =>
            (editor.note[key] =
              key === 'alpha' ? value(e, editor.note.alpha, 0, 255, true) : value(e, editor.note[key]))}
        /></label
      >
    {/each}
    <button
      class="entry"
      onclick={() =>
        Object.assign(editor.note, {
          above: 1,
          is_fake: 0,
          alpha: 255,
          size: 1,
          speed: 1,
          y_offset: 0,
          visible_time: 999999,
        })}>Reset note defaults</button
    >
  </details>
  <details>
    <summary>New lines</summary>
    {#each lines as [key, label]}
      <label class="field"
        >{label}<input
          aria-label={'New line ' + label}
          type="number"
          step="any"
          value={editor.line[key]}
          onchange={(e) =>
            (editor.line[key] =
              key === 'alpha' ? value(e, editor.line.alpha, -255, 255) : value(e, editor.line[key]))}
        /></label
      >
    {/each}
    <button class="entry" onclick={() => (editor.line = { x: 0, y: 0, rotation: 0, alpha: 255, speed: 10 })}
      >Reset line defaults</button
    >
  </details>
{/if}
