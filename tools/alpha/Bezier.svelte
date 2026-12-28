<script lang="ts">
  import { untrack } from 'svelte';
  import { type Interval } from './model';
  let { event, save }: { event: Interval; save: (points: number[]) => void } = $props();
  let points = $state(untrack(() => event.bezier?.slice() ?? [0.25, 0.1, 0.25, 1]));
  const valid = $derived(
    points.every(Number.isFinite) && [points[0], points[2]].every((x) => x >= 0 && x <= 1)
  );
  const X = (x: number) => 12 + 376 * x;
  const Y = (y: number) => 138 - 110 * y;
  const at = (i: number) => X(points[i]) + ',' + Y(points[i + 1]);
  let gesture: { id: number; handle: number; original: number[] } | undefined;
  function down(e: PointerEvent & { currentTarget: HTMLCanvasElement }) {
    if (gesture || !e.isPrimary || e.button !== 0 || !valid) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const d = (i: number) =>
      Math.hypot(
        e.clientX - rect.x - (X(points[i]) * rect.width) / 400,
        e.clientY - rect.y - (Y(points[i + 1]) * rect.height) / 166
      );
    const handle = d(0) <= d(2) ? 0 : 2;
    if (d(handle) > 26) return;
    gesture = { id: e.pointerId, handle, original: [...points] };
    e.currentTarget.setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent & { currentTarget: HTMLCanvasElement }) {
    if (!gesture || gesture.id !== e.pointerId) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const round = (n: number) => Math.round(n * 1000) / 1000;
    points[gesture.handle] = round(
      Math.min(1, Math.max(0, (((e.clientX - rect.x) * 400) / rect.width - 12) / 376))
    );
    points[gesture.handle + 1] = round((138 - ((e.clientY - rect.y) * 166) / rect.height) / 110);
  }
  function finish(e: PointerEvent) {
    if (!gesture || gesture.id !== e.pointerId) return;
    if (e.type !== 'pointerup') points = gesture.original;
    gesture = undefined;
  }
</script>

<div class="bezier">
  <svg aria-hidden="true" viewBox="0 0 400 166" preserveAspectRatio="none">
    <path
      d="M12 28H388V138H12Z M106 28V138M200 28V138M294 28V138M12 83H388"
      fill="none"
      stroke="var(--edge)"
    />
    {#if valid}
      <path d={'M12 138L' + at(0) + 'M388 28L' + at(2)} stroke="var(--sub)" stroke-dasharray="4 2" />
      <path
        d={'M12 138C' + at(0) + ' ' + at(2) + ' 388 28'}
        stroke="var(--hi)"
        stroke-width="2"
        fill="none"
      />
      {#each [0, 2] as i}
        <circle
          cx={X(points[i])}
          cy={Y(points[i + 1])}
          r="6"
          fill="var(--field)"
          stroke="var(--fg)"
          stroke-width="2"
        />
      {/each}
    {/if}
  </svg>
  <canvas
    aria-label="Bezier handles"
    onpointerdown={down}
    onpointermove={move}
    onpointerup={finish}
    onpointercancel={finish}
    onlostpointercapture={finish}
  ></canvas>
</div>
<div class="pair">
  {#each ['X1', 'Y1', 'X2', 'Y2'] as label, i}
    <label class="field">{label}<input type="number" step=".01" bind:value={points[i]} /></label>
  {/each}
  <button onclick={() => (points = [0.25, 0.1, 0.25, 1])}>Reset draft</button>
  <button class="primary" disabled={!valid} onclick={() => save([...points])}>Apply Bezier</button>
</div>
