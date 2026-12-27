<script lang="ts">
 const paths = {
  folder:'M3 6a2 2 0 0 1 2-2h5l3 3h6a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z M3 10h18',
  undo:'M9 5 3 11l6 6 M3 11h11a6 6 0 0 1 6 6v2',
  redo:'M15 5l6 6-6 6 M21 11H10a6 6 0 0 0-6 6v2',
  save:'M4 3h12l5 5v13H3V3Z M8 3v6h8V3 M8 21v-7h8v7',
  export:'M12 16V3m-5 5 5-5 5 5 M4 14v6h16v-6',
  theme:'M21 13A9 9 0 1 1 11 3a8 8 0 0 0 10 10Z',
  play:'M6 4l13 8-13 8Z',pause:'M6 5h4v14H6Z M14 5h4v14h-4Z',
  start:'M5 5v14 M19 5 8 12l11 7Z',
  left:'M15 5 8 12l7 7',right:'M9 5l7 7-7 7',
  add:'M12 5v14M5 12h14',minus:'M5 12h14',
  trash:'M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15 M10 10v7m4-7v7',
  close:'M5 5l14 14M19 5 5 19',
  zoom:'M18 10a8 8 0 1 1-16 0 8 8 0 0 1 16 0 M16 16l6 6',
  grid:'M8 3v18M16 3v18M3 8h18M3 16h18',
  expand:'M9 4H4V9 M15 4H20V9 M4 15V20H9 M15 20H20V15',
  restore:'M4 9H9V4 M15 4V9H20 M4 15H9V20 M15 20V15H20'
 };
 let {name}:{name:keyof typeof paths}=$props();
</script>
<svg aria-hidden="true" width="17" height="17" viewBox="0 0 24 24" fill={name==='play'||name==='pause'?'currentColor':'none'} stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d={paths[name]}/></svg>
