<script lang="ts">
  let {
    side = false,
    value,
    change,
  }: { side?: boolean; value: number; change: (n: number) => void } = $props();
  let drag: { id: number; start: number; initial: number; width: number } | undefined;
  function down(e: PointerEvent) {
    if (!e.isPrimary || e.button !== 0) return;
    const b = e.currentTarget as HTMLElement;
    const parent = b.parentElement!;
    drag = {
      id: e.pointerId,
      start: e.clientX,
      initial: value,
      width: parent.clientWidth - parseFloat(getComputedStyle(parent).getPropertyValue('--side')),
    };
    b.setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!drag || drag.id !== e.pointerId) return;
    change(drag.initial + (e.clientX - drag.start) * (side ? -1 : 1 / drag.width));
  }
  function end(e: PointerEvent) {
    if (drag?.id !== e.pointerId) return;
    if (e.type === 'pointerup') move(e);
    else change(drag.initial);
    drag = undefined;
  }
</script>

<button
  class={['divider', { side }]}
  aria-label={side ? 'Resize sidebar' : 'Resize grids'}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={end}
  onpointercancel={end}
  onlostpointercapture={end}
  onkeydown={(e) => {
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      e.preventDefault();
      change(value + (e.key === 'ArrowRight' ? 1 : -1) * (side ? -12 : 0.025));
    }
  }}
></button>
