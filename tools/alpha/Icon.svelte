<script lang="ts">
  const paths = {
    down: 'm5 9 7 7 7-7',
    lock: 'M5 10H19V21H5Z M8 10V7a4 4 0 0 1 8 0M12 14V17',
    wave: 'M2 10v4M6 6v12M10 3v18M14 8v8M18 5v14M22 10v4',
    stack: 'M3 7l9-4 9 4-9 4zM3 12l9 4 9-4M3 17l9 4 9-4',
    eye: 'M2 12Q12 -3 22 12Q12 27 2 12M9 12a3 3 0 1 0 6 0 3 3 0 1 0-6 0',
    more: 'M4 12h1m6.5 0h1m6.5 0h1',
    detach: 'M9 5H4V20H19V15M13 4H20V11M20 4 11 13',
    curve: 'M3 19C13 19 10 5 21 5M3 16v5M21 3v5',
    select: 'M5 3 19 14 12 14 9 20Z M12 14L16 21',
    box: 'M4 8V4H8M10.5 4h3M16 4h4v4M20 10.5v3M20 16v4h-4M13.5 20h-3M8 20H4v-4M4 13.5v-3',
    erase: 'M3 14 14 3 21 10 11 20H8Z M8 9l7 7M10 20H21',
    preview: 'M2 4H22V19H2Z M10 8L15 11.5L10 15Z',
    options: 'M3 6H7M11 6H21M3 17H14M18 17H21M7 3H11V9H7ZM14 14H18V20H14Z',
    panel: 'M2 4H22V20H2Z M15 4V20',
    folder: 'M3 6a2 2 0 0 1 2-2h5l3 3h6a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z M3 10h18',
    undo: 'M9 5 3 11l6 6 M3 11h11a6 6 0 0 1 6 6v2',
    redo: 'M15 5l6 6-6 6 M21 11H10a6 6 0 0 0-6 6v2',
    save: 'M4 3h12l5 5v13H3V3Z M8 3v6h8V3 M8 21v-7h8v7',
    export: 'M12 16V3m-5 5 5-5 5 5 M4 14v6h16v-6',
    theme: 'M21 13A9 9 0 1 1 11 3a8 8 0 0 0 10 10Z',
    play: 'M6 4l13 8-13 8Z',
    pause: 'M6 5h4v14H6Z M14 5h4v14h-4Z',
    start: 'M5 5v14 M19 5 8 12l11 7Z',
    left: 'M15 5 8 12l7 7',
    right: 'M9 5l7 7-7 7',
    add: 'M12 5v14M5 12h14',
    minus: 'M5 12h14',
    trash: 'M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15 M10 10v7m4-7v7',
    close: 'M5 5l14 14M19 5 5 19',
    zoom: 'M18 10a8 8 0 1 1-16 0 8 8 0 0 1 16 0 M16 16l6 6',
    grid: 'M8 3v18M16 3v18M3 8h18M3 16h18',
    expand: 'M9 4H4V9 M15 4H20V9 M4 15V20H9 M15 20H20V15',
    restore: 'M4 9H9V4 M15 4V9H20 M4 15H9V20 M15 20V15H20',
  };
  let { name }: { name: keyof typeof paths } = $props();
  const solid = $derived(name === 'play' || name === 'pause');
  const mask = $derived(
    'url("data:image/svg+xml,' +
      encodeURIComponent(
        `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="${paths[name]}" fill="${solid ? 'black' : 'none'}" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>`
      ) +
      '")'
  );
</script>

{#if solid || name === 'save' || name === 'undo' || name === 'redo'}
  <span class="symbol" aria-hidden="true" style:mask-image={mask} style:-webkit-mask-image={mask}></span>
{:else}
  <svg
    aria-hidden="true"
    width="17"
    height="17"
    viewBox="0 0 24 24"
    fill={name === 'play' || name === 'pause' ? 'currentColor' : 'none'}
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linecap="round"
    stroke-linejoin="round"><path d={paths[name]} /></svg
  >
{/if}
