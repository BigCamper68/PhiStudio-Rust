<script lang="ts">
  import Icon from './Icon.svelte';
  import type { State, Action } from './model';
  let { doc, send, resume }: { resume: () => void; doc: State; send: (action: Action) => void } = $props();
  let title = $state('Untitled'),
    bpm = $state(150),
    query = $state('');
  const ready = $derived(doc.inputs.audio && doc.inputs.image);
  const match = (s: string) => s.toLowerCase().includes(query.trim().toLowerCase());
  const copies = $derived(doc.library.filter(match));
  const packages = $derived(doc.packages.filter((p) => match(p.name)));
</script>

<div class="projectLayout">
  <div class="library">
    <div class="row">
      <h3>Library</h3>
      <div class="fill"></div>
      <input aria-label="Search projects" type="search" placeholder="Search projects" bind:value={query} />
    </div>
    <button class="current" onclick={resume}
      ><Icon name="play" /><b>{doc.title}{doc.dirty ? ' *' : ''}</b>
      <div class="fill"></div>
      <small>Continue editing</small></button
    >
    {#if packages.length}
      <h3>Packages</h3>
      {#each packages as p}
        <button class="entry" onclick={() => send({ op: 'browse', key: p.key })}>
          <Icon name="folder" /><b>{p.name}</b>
          <div class="fill"></div>
          <small>{p.notes} notes</small>
        </button>
      {/each}
    {/if}
    <h3>Saved on this device</h3>
    {#each copies as key}
      <button class="entry" onclick={() => send({ op: 'open', key })}
        ><Icon name="folder" />
        <b>{key.slice(key.indexOf('-', 6) + 1, -5)}</b>
        <div class="fill"></div>
        <small>{new Date(Number(key.split('-')[1])).toLocaleString()}</small>
      </button>
    {:else}<p>{query ? 'No matching copies.' : 'Use Save to keep a new copy here.'}</p>{/each}
  </div>
  <div class="projectActions">
    <h3>New chart</h3>
    <div class="row new">
      <input aria-label="Chart title" maxlength="48" bind:value={title} />
      <input aria-label="BPM" type="number" min="1" max="1000" bind:value={bpm} /> BPM
      <button class="primary" onclick={() => send({ op: 'blank', title, bpm })}>Create</button>
    </div>
    <details>
      <summary>Project with music and artwork</summary>
      <button class="entry" onclick={() => send({ op: 'audio' })}
        >Choose music
        <div class="fill"></div>
        <b>{doc.inputs.audio?.name || 'Up to 64 MiB'}</b></button
      >
      <button class="entry" onclick={() => send({ op: 'image' })}
        >Choose image
        <div class="fill"></div>
        <b>{doc.inputs.image?.name || 'Up to 32 MiB'}</b></button
      >
      <p>{doc.inputs.audio?.details || 'Audio'} · {doc.inputs.image?.details || 'Artwork'}</p>
      <div class="pair">
        <button disabled={!ready} onclick={() => send({ op: 'blank', title, bpm, media: true })}
          >Create with media</button
        >
        <button disabled={!ready || !!doc.origin} onclick={() => send({ op: 'attach' })}
          >Use current chart</button
        >
      </div>
      <p>
        Create uses the title and BPM above. A standalone chart can also become a new project with all current
        edits and a fresh history.
      </p>
    </details>
    <h3>Import & export</h3>
    <div class="pair">
      <button onclick={() => send({ op: 'import' })}>Import JSON / PEC</button>
      <button onclick={() => send({ op: 'archive' })}>Import ZIP / PEZ</button>
      <button onclick={() => send({ op: 'export' })}><Icon name="export" />Export JSON</button>
      <button onclick={() => send({ op: 'pack' })}><Icon name="export" />Export ZIP</button>
    </div>
    <p>Save keeps a local copy. ZIP includes project resources.</p>
    <h3>Samples</h3>
    <div class="row">
      <button onclick={() => send({ op: 'meridian' })}>Meridian</button>
      <button onclick={() => send({ op: 'demo' })}>Demo</button>
      <button onclick={() => send({ op: 'dense' })}>2,400 notes</button>
    </div>
  </div>
</div>
