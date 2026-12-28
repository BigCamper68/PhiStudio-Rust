<script lang="ts">
  import Divider from './Divider.svelte';
  import { choices } from './choices';
  let pickerUI: ReturnType<typeof choices>;
  let screenWidth = $state(innerWidth),
    split = $state(0.56),
    sideWidth = $state(0);
  const maxSide = $derived(Math.max(140, Math.min(400, screenWidth - 260)));
  const clampSide = (n: number) => Math.min(maxSide, Math.max(190, n));
  function resizeSide(n: number) {
    large = false;
    sideWidth = clampSide(n);
  }

  import { onMount } from 'svelte';
  import Bezier from './Bezier.svelte';
  import Chart from './Chart.svelte';
  import Settings from './Settings.svelte';
  import Tools from './Tools.svelte';
  import Files from './Files.svelte';
  import Icon from './Icon.svelte';
  import { navigation } from './navigation';
  import Timeline from './Timeline.svelte';
  import Inspector from './Inspector.svelte';
  import {
    hues,
    channels,
    fmt,
    type Selection,
    type Group,
    type ToolCommand,
    emptyGroup,
    describe,
    eventSet,
    kinds,
    seconds,
    position,
    timecode,
    segment,
    endBeat,
    updateLines,
    type State,
    type Controls,
    type MediaReport,
    type Picker,
    type Action,
  } from './model';
  let picker = $state.raw<Picker>();
  let receivedMedia = $state.raw<MediaReport>();
  let showWave = $state(true),
    musicVolume = $state(80),
    hitsVolume = $state(60);
  $effect(() => window.Phi.volume(musicVolume / 100, hitsVolume / 100));
  let doc = $state.raw<State>();
  let line = $state(0),
    selection = $state<Selection>(null),
    grid = $state(4),
    zoom = $state(7.82);
  let expanded = $state(false);
  let light = $state(false),
    playing = $state(false),
    sec = $state(0),
    lastSync = 0;
  let modal = $state('File'),
    pending = $state<Action | null>(null),
    discard = $state<Action | null>(null);
  let toast = $state(''),
    previewError = $state(false);
  let viewport = $state<HTMLElement>();
  let last = 0,
    timer = 0,
    waitingUntil = 0;
  let notes = $derived(doc?.lines[line]?.notes ?? []);
  let layer = $state(0),
    tool = $state('Select'),
    box = $state.raw<Group>(emptyGroup()),
    speed = $state(1);
  let columns = $state(21),
    snapX = $state(true),
    scrollSpeed = $state(1);
  let lock = $state(false),
    camera = $state(0),
    additive = $state(false),
    visible = $state(channels.map((_, i) => i)),
    overlay = $state(false),
    sidebar = $state(true),
    events = $state(true),
    large = $state(false);
  const docked = $derived(!!modal && !['File', 'Choose chart', 'Bezier'].includes(modal) && !expanded);
  const blocking = $derived((!!modal && !docked) || !!discard);
  const side = $derived(
    sidebar || docked
      ? clampSide(large ? Math.max(300, screenWidth * 0.36) : sideWidth || Math.max(196, screenWidth * 0.24))
      : 0
  );
  let editor = $state<Controls>();
  let sent = '';
  const preferences = $derived({
    grid,
    columns,
    zoom,
    scrollSpeed,
    lock,
    snapX,
    light,
    showWave,
    split,
    sideWidth,
    musicVolume,
    hitsVolume,
    editor,
  });
  function flushSettings() {
    if (!editor) return;
    const raw = JSON.stringify({ preferences, active: line });
    if (raw === sent) return;
    window.Phi.configure(raw);
    sent = raw;
  }
  $effect(() => {
    if (!editor) return;
    const raw = JSON.stringify({ preferences, active: line });
    if (raw === sent) return;
    const id = setTimeout(flushSettings, 130);
    return () => clearTimeout(id);
  });
  let tracks = $derived(doc?.lines[line]?.layers[layer] ?? []);
  let channel = $derived(selection?.channel ?? -1);
  let pick = $derived(selection && channel < 0 ? notes[selection.id] : undefined);
  let event = $derived(selection && channel >= 0 ? tracks[channel]?.[selection.id] : undefined);
  const marked = $derived<Group>(
    selection
      ? { notes: channel < 0 ? [selection.id] : [], events: channel < 0 ? [] : [[channel, selection.id]] }
      : box
  );
  const batchLabel = $derived(describe(box));
  let lineName = $derived('L' + (line + 1) + ' · ' + (doc?.lines[line]?.name || 'Line ' + (line + 1)));
  let beat = $derived(doc ? position(doc, sec) : 0);
  let limit = $derived(doc ? endBeat(doc) : 16);
  const media = $derived(
    receivedMedia && receivedMedia.generation === doc?.generation ? receivedMedia : undefined
  );
  let length = $derived(
    doc ? Math.max(seconds(doc, limit), media?.duration ? media.duration - doc.media.offset : 0) : 10
  );
  let tempo = $derived(doc ? segment(doc, beat, 0)[2] : 150);
  const history = $derived(
    doc?.chart.history.map(([label, applied], i) => ({ label, applied, cursor: i + 1 })).reverse() ?? []
  );
  let busy = $derived(!!pending);
  let progress = $state(false);
  $effect(() => {
    if (!busy) {
      progress = false;
      return;
    }
    const id = window.setTimeout(() => (progress = true), 250);
    return () => clearTimeout(id);
  });

  let suspendId = 0;
  function viewControls() {
    return {
      beat,
      zoom,
      speed: scrollSpeed,
      busy: busy || blocking,
      seek,
      pause: () => {
        const resume = playing,
          id = suspendId;
        pause();
        return () => {
          if (resume && id === suspendId && !modal && !discard && !busy) move(sec, true);
        };
      },
      scale: (size: number, at?: number) => {
        zoom = size;
        if (at !== undefined) seek(at);
      },
    };
  }
  // Shared geometry and handlers keep both timelines in sync.
  let panels = $derived({
    doc: doc!,
    editor: editor!,
    viewControls,
    columns,
    snapX,
    scrollSpeed,
    wave: showWave ? media : undefined,
    line,
    tracks,
    beat,
    selection,
    box,
    marked,
    grid,
    zoom,
    light,
    busy,
    tool,
    lock,
    camera,
    pan,
    visible,
    additive,
    overlay,
    select,
    seek,
    pause,
    commit,
    group,
  });
  const opens = ['blank', 'meridian', 'demo', 'dense', 'import', 'open', 'activate'];
  function notify(message: string) {
    toast = message;
    clearTimeout(timer);
    timer = window.setTimeout(() => (toast = ''), 3600);
  }
  function move(time: number, play = false) {
    sec = Math.max(0, Math.min(length, time));
    last = sec;
    lastSync = performance.now();
    waitingUntil = lastSync + 60;
    playing = play;
    window.Phi.move(Math.round(sec * 1000), playing, speed);
  }
  function pause() {
    if (playing) move(sec);
  }
  function seek(b: number) {
    if (doc) move(seconds(doc, Math.max(0, b)));
  }
  function play() {
    move(sec >= length - 0.001 ? 0 : sec, !playing);
  }

  function select(s: Selection) {
    if (docked) modal = '';
    selection = s;
    box = emptyGroup();
  }
  function group(ids: Group) {
    selection = null;
    box = ids;
    if (ids.notes.length || ids.events.length) sidebar = true;
  }
  function selectScope(scope: string) {
    const invert = scope === 'invert';
    const oldNotes = new Set(marked.notes);
    const oldEvents = eventSet(marked);
    const ids = emptyGroup();
    if (scope !== 'events') ids.notes = notes.filter((n) => !invert || !oldNotes.has(n.id)).map((n) => n.id);
    if (scope !== 'notes' && events)
      for (const ch of visible) {
        for (const item of tracks[ch] ?? [])
          if (!invert || !oldEvents[ch].has(item.id)) ids.events.push([ch, item.id]);
      }
    modal = '';
    tool = 'Select';
    additive = false;
    group(ids);
  }
  function apply(command: ToolCommand) {
    commit({ op: 'tool', ...marked, command });
  }
  function clipboard(name: string) {
    if (name === 'paste') {
      if (doc?.clipboard.length) apply({ name, slot: 0, beat, original: false, mirrored: false });
    } else if (selection || batchLabel) apply({ name });
  }
  function pan(value: number) {
    camera = Math.max(-9325, Math.min(9325, Math.round(value)));
  }
  function toggleChannel(id: number) {
    if (visible.includes(id)) {
      if (visible.length === 1) return;
      if (channel === id) select(null);
      if (box.events.length) box = { ...box, events: box.events.filter(([ch]) => ch !== id) };
      visible = visible.filter((n) => n !== id);
    } else visible = [...visible, id].sort((a, b) => a - b);
  }
  function open(name: string) {
    pause();
    if (name === 'File') expanded = false;
    modal = name;
  }
  function choose(name: string) {
    modal = '';
    tool = name;
    if (!additive || !['Select', 'Box'].includes(name)) select(null);
    if (!['Select', 'Box'].includes(name)) additive = false;
    pause();
    if (name === 'Event') events = true;
  }
  function commit(action: Action) {
    send({ ...action, line, layer, grid });
  }
  function switchLine(n: number) {
    pause();
    line = n;
    layer = 0;
    select(null);
  }
  function toggleEvents() {
    events = !events;
    if (!events) {
      if (event) select(null);
      if (box.events.length) box = { ...box, events: [] };
      if (tool === 'Event') tool = 'Select';
    }
  }
  function remove() {
    if (event) commit({ op: 'event', channel, index: event.id, remove: true });
    else if (pick) commit({ op: 'delete', index: pick.id });
    else if (batchLabel) apply({ name: 'delete' });
  }
  function send(action: Action, force = false) {
    if (busy) return;
    flushSettings();
    pause();
    if (!force && doc?.dirty && (opens.includes(action.op) || action.op === 'close')) {
      discard = action;
      return;
    }
    discard = null;
    if (action.op === 'close' && doc?.dirty) action = { op: 'discard' };
    if (action.op === 'close') {
      window.Phi.close();
      return;
    }
    pending = action;
    window.Phi.post(
      JSON.stringify({ ...action, incremental: !!doc, view: { beat, line }, revision: doc?.revision ?? 0 })
    );
  }
  function receive(raw: string) {
    const action = pending;
    pending = null;
    const data = JSON.parse(raw);
    if (data.error) {
      notify(data.error);
      if (!doc) clearTimeout(timer);
      return;
    }
    if (!action) return;
    if (action.op === 'discard') {
      window.Phi.close();
      return;
    }
    if (data.checkpointWarning) queueMicrotask(() => notify(data.checkpointWarning));
    if ((action.op === 'audio' || action.op === 'image') && doc) {
      doc = { ...doc, inputs: data.inputs };
      return;
    }
    if (data.picker && doc) {
      doc = { ...doc, packages: data.packages };
      picker = data.picker;
      modal = 'Choose chart';
      return;
    }
    if (modal === 'Bezier' && action.op === 'event') modal = '';
    const beforeBeat = beat;
    if (data.delta) {
      data.lines = updateLines(doc, data.delta);
      if (!data.lines) {
        send({ op: 'state' });
        return;
      }
      delete data.delta;
    }
    if (data.preferences) {
      ({
        grid,
        columns,
        zoom,
        scrollSpeed,
        lock,
        snapX,
        light,
        showWave,
        split,
        sideWidth,
        musicVolume,
        hitsVolume,
        editor,
      } = data.preferences);
      delete data.preferences;
    }
    doc = data as State;
    if (line >= doc.lines.length) switchLine(doc.lines.length - 1);
    if (doc.lines.length === 1) overlay = false;
    if (opens.includes(action.op) || action.op === 'state' || action.op === 'attach') {
      switchLine(0);
      camera = 0;
      additive = false;
      overlay = false;
      visible = channels.map((_, i) => i);
      tool = 'Select';
      modal = action.op === 'state' ? 'File' : '';
      large = false;
      expanded = false;
      events = true;
      sidebar = true;
      const sample = action.op === 'meridian' || (action.op === 'state' && doc.revision === 0);
      if (action.op === 'state' && doc.restored) {
        switchLine(doc.restored.line);
        seek(doc.restored.beat);
        notify('Recovered unsaved work · Save to keep a copy');
      } else if (sample) {
        select({ channel: 0, id: 2 });
        move(18);
      } else {
        select(doc.lines[0].notes.length ? { channel: -1, id: 0 } : null);
        move(action.op === 'demo' ? 0.3 : 0);
      }
    } else if (action.op === 'manage') {
      modal = '';
      if (doc.focus !== null && doc.focus !== line) switchLine(doc.focus);
      else select(null);
      seek(beforeBeat);
      if (doc.chart.undo) notify(doc.chart.undo);
    } else if (action.op === 'tool' && doc.group) {
      modal = '';
      const result = doc.group;
      const name = (action.command as ToolCommand).name;
      if (name === 'copy') {
        notify('Copied ' + describe(marked));
        return;
      }
      if (name === 'cut') notify('Cut ' + describe(marked));
      line = result.line ?? line;
      layer = result.layer ?? layer;
      if (result.events.length) {
        events = true;
        const show = new Set(visible);
        for (const [ch] of result.events) show.add(ch);
        visible = [...show].sort((a, b) => a - b);
      }
      if (result.notes.length + result.events.length === 1) {
        const [ch, id] = result.events[0] ?? [-1, result.notes[0]];
        select({ channel: ch, id });
      } else group({ notes: result.notes, events: result.events });
      if (!action.gesture) {
        tool = 'Select';
        additive = false;
        const at = Math.min(
          ...result.notes.map((i) => notes[i].beat),
          ...result.events.map(([ch, i]) => tracks[ch][i].beat)
        );
        if (Number.isFinite(at) && (at < beat - 0.155 * zoom || at > beat + 0.845 * zoom)) seek(at);
        else move(sec);
      } else move(sec);
    } else if (action.op === 'save' || action.op === 'export' || action.op === 'pack') {
      modal = '';
      notify(
        action.op === 'save'
          ? 'Copy saved in File'
          : action.op === 'pack'
            ? 'ZIP exported to Downloads'
            : 'RPE JSON exported to Downloads'
      );
    } else {
      select(
        doc.event
          ? { channel: doc.event[0], id: doc.event[1] }
          : doc.selected !== null
            ? { channel: -1, id: doc.selected }
            : null
      );
      if (action.op === 'undo' || action.op === 'redo' || action.op === 'history') {
        modal = '';
        if (doc.focus !== null && doc.focus !== line) switchLine(doc.focus);
        seek(beforeBeat);
        return;
      }
      const target = event ?? pick;
      if (pick && !action.gesture && Math.abs(pick.x - camera) > 675) pan(pick.x);
      if (
        target &&
        !action.gesture &&
        (target.beat < beat - 0.155 * zoom || target.beat > beat + 0.845 * zoom)
      )
        seek(target.beat);
      else move(sec);
    }
  }
  function back() {
    if (pickerUI?.dismiss()) return;
    if (busy) return;
    if (discard) discard = null;
    else if (modal) modal = '';
    else if (expanded) expanded = false;
    else if (large) large = false;
    else open('File');
  }
  function shortcuts(e: KeyboardEvent) {
    if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement) return;
    if (e.key === 'Escape') {
      back();
      return;
    }
    if (blocking || busy || !doc) return;
    if (e.code === 'Space') {
      e.preventDefault();
      play();
    }
    if (expanded) return;
    if (e.key === 'Delete') remove();
    if (e.ctrlKey || e.metaKey) {
      const key = e.key.toLowerCase();
      const names: Record<string, string> = { c: 'copy', x: 'cut', v: 'paste', d: 'duplicate' };
      if (key === 'a') {
        e.preventDefault();
        selectScope('both');
        return;
      }
      if (names[key]) {
        e.preventDefault();
        clipboard(names[key]);
        return;
      }
      const op =
        key === 's' ? 'save' : key === 'y' ? 'redo' : key === 'z' ? (e.shiftKey ? 'redo' : 'undo') : null;
      if (op) {
        e.preventDefault();
        send({ op });
      }
    }
  }
  function bounds() {
    if (!viewport || modal || discard || previewError) {
      window.Phi.viewport(0, 0, 0, 0);
      return;
    }
    const b = viewport.getBoundingClientRect();
    window.Phi.viewport(b.x / innerWidth, b.y / innerHeight, b.width / innerWidth, b.height / innerHeight);
  }
  $effect(() => {
    if (!viewport || modal || discard || previewError) return;
    const ro = new ResizeObserver(bounds);
    ro.observe(viewport);
    const nav = navigation(viewport, { get: viewControls });
    return () => {
      ro.disconnect();
      nav.destroy();
      window.Phi.viewport(0, 0, 0, 0);
    };
  });
  onMount(() => {
    pickerUI = choices(document.querySelector('main')!, bounds);
    window.receive = receive;
    window.preferenceError = () => {
      sent = '';
      notify('Could not save settings');
    };
    window.mediaReady = (raw) => {
      receivedMedia = JSON.parse(raw);
    };
    window.back = back;
    window.suspendPlayback = () => {
      suspendId++;
      flushSettings();
      playing = false;
    };
    window.clockTick = (ms) => {
      previewError = ms === -2;
      if (previewError) playing = false;
      if (ms < 0 || !playing || performance.now() < waitingUntil) return;
      last = ms / 1000;
      lastSync = performance.now();
    };
    let frame: number;
    function animate(now: number) {
      if (playing) {
        sec = last + speed * Math.min(0.15, Math.max(0, (now - lastSync) / 1000));
        if (sec >= length) move(length);
      }
      frame = requestAnimationFrame(animate);
    }
    send({ op: 'state' });
    frame = requestAnimationFrame(animate);
    return () => {
      pickerUI.destroy();
      cancelAnimationFrame(frame);
    };
  });
</script>

<svelte:window bind:innerWidth={screenWidth} onkeydown={shortcuts} onresize={bounds} />
<main
  style:--side={side + 'px'}
  style:--divider={(screenWidth - side) * split + 'px'}
  class={{ light, expanded }}
  aria-busy={busy}
>
  {#if doc && editor}
    <header inert={blocking}>
      <button aria-label="Projects" onclick={() => open('File')}><Icon name="folder" />Projects</button>
      <i></i>
      <select
        aria-label="Playback speed"
        value={speed}
        onchange={(e) => {
          speed = Number(e.currentTarget.value);
          move(sec, playing);
        }}
      >
        {#each [0.25, 0.5, 0.75, 1, 1.5] as n}<option value={n}>{n}×</option>{/each}
      </select>
      <button
        class="play"
        aria-label={playing ? 'Pause' : 'Play'}
        disabled={busy || previewError}
        onclick={play}><Icon name={playing ? 'pause' : 'play'} /></button
      >
      <button aria-label="Save copy" disabled={busy} onclick={() => send({ op: 'save' })}
        ><Icon name="save" /><span class="wide">Save</span></button
      >
      <button aria-label="Undo" disabled={!doc.undo || busy} onclick={() => send({ op: 'undo' })}
        ><Icon name="undo" /></button
      >
      <button aria-label="Redo" disabled={!doc.redo || busy} onclick={() => send({ op: 'redo' })}
        ><Icon name="redo" /></button
      >
      <i></i>
      <div class="title">{doc.title || 'Untitled'}{doc.dirty ? ' *' : ''}</div>
      <div class="fill"></div>
      <button class="wide" aria-label="Transport controls" onclick={() => open('Transport')}
        >Transport<Icon name="down" /></button
      >
      <input
        aria-label="Seek"
        type="range"
        min="0"
        max={length}
        step="0.001"
        value={sec}
        oninput={(e) => move(e.currentTarget.valueAsNumber)}
      />
      <small class="wide">{timecode(length).slice(0, 5)}</small>
    </header>
    {#if expanded}
      <div class="viewport" bind:this={viewport}>
        {#if previewError}<span class="error">Preview unavailable for this chart</span>{/if}
      </div>
    {:else}
      <div
        class={['workspace', { simple: !events, hiddenPanel: !sidebar, large: large && sidebar }]}
        style:grid-template-columns={events
          ? 'minmax(0,' + split + 'fr) minmax(0,' + (1 - split) + 'fr) ' + side + 'px'
          : 'minmax(0,1fr) ' + side + 'px'}
        inert={blocking}
      >
        <section>
          <div class="head">
            <span class="mode">Notes</span><i></i>
            <button
              aria-label="Reset horizontal camera"
              title="Reset horizontal camera"
              disabled={!camera}
              onclick={() => pan(0)}>X {camera}</button
            >
            <button
              class={{ active: lock }}
              aria-label="X lock"
              title="Lock horizontal scrolling"
              aria-pressed={lock}
              onclick={() => (lock = !lock)}
              ><Icon name="lock" /><span class="wide">{lock ? 'X locked' : 'Lock X'}</span></button
            >
            <button onclick={() => open('Grid')}><Icon name="grid" />1/{grid}</button>
            <div class="fill"></div>
            <button
              aria-label="Multi-line"
              disabled={doc.lines.length < 2}
              aria-pressed={overlay}
              class={{ active: overlay }}
              onclick={() => (overlay = !overlay)}
              ><Icon name="stack" /><span class="wide">Multi-line</span></button
            >
          </div>
          <div class="scale"><span>{camera - 675}</span><span>{camera}</span><span>{camera + 675}</span></div>
          <div class="curtain"><Timeline {...panels} /></div>
        </section>
        {#if events}
          <section>
            <div class="head">
              <span class="mode">Events</span><i></i>
              <select
                aria-label="Event layer"
                value={layer}
                disabled={busy}
                onchange={(e) => {
                  pause();
                  select(null);
                  layer = Number(e.currentTarget.value);
                }}
              >
                {#each [0, 1, 2, 3] as n}<option value={n}>Layer {n}</option>{/each}
              </select>
              <div class="fill"></div>
              <button
                aria-label="Visible tracks"
                title="Visible tracks"
                class={{ active: visible.length < channels.length }}
                onclick={() => open('Visible tracks')}><Icon name="eye" /></button
              >
            </div>
            <div class="scale channels">
              {#each visible as i}<span style:color={light ? '' : hues[i]}>{channels[i]}</span>{/each}
            </div>
            <div class="curtain"><Timeline {...panels} events /></div>
          </section>
        {/if}
        {#if events}<Divider value={split} change={(n) => (split = Math.max(0.35, Math.min(0.7, n)))} />{/if}
        {#if side}<Divider side value={side} change={resizeSide} />{/if}
        {#if sidebar && !docked}
          <div class="dock">
            <nav>
              <button onclick={() => open('Windows')}><Icon name="panel" />Panels</button><button
                onclick={() => open('Chart')}>Chart</button
              ><button aria-label="History" onclick={() => open('History')}><Icon name="undo" /></button>
            </nav>
            <Inspector
              note={pick}
              {event}
              {channel}
              {lineName}
              {tool}
              {batchLabel}
              {apply}
              {open}
              {grid}
              {busy}
              {commit}
              {large}
              {remove}
              hide={() => (sidebar = false)}
              focus={() => (large = !large)}
              clear={() => select(null)}
            />
          </div>
        {/if}
      </div>
    {/if}
    <footer inert={blocking}>
      {#if expanded}
        <button aria-label="Return to start" onclick={() => move(0)}><Icon name="start" /></button>
        <button aria-label="Previous step" onclick={() => seek(beat - 1 / grid)}><Icon name="left" /></button>
        <button aria-label="Next step" onclick={() => seek(beat + 1 / grid)}><Icon name="right" /></button>
        <div class="fill"></div>
        <button onclick={() => (expanded = false)}><Icon name="restore" />Editor</button>
      {:else}
        <div class="strip">
          {#each ['Select', ...kinds, 'Event', 'Box', 'Erase'] as name, i}
            <button
              aria-label={name}
              aria-pressed={tool === name}
              class={{ active: tool === name }}
              onclick={() => choose(name)}
            >
              {#if i >= 1 && i <= 4}<img src={window.noteSkin[i - 1]} class={{ hold: i === 2 }} alt="" />
              {:else}<Icon name={i === 0 ? 'select' : i === 5 ? 'add' : i === 6 ? 'box' : 'erase'} />{/if}
              <span>{name}</span>
            </button>
          {/each}
          <i></i>
          {#each ['Grid', 'Edit', 'Tools'] as name}
            <button onclick={() => open(name)}>{name}<Icon name="down" /></button>
          {/each}
          <button
            aria-label="Add"
            title="Add or remove objects from selection"
            aria-pressed={additive}
            class={{ active: additive }}
            onclick={() => {
              pause();
              additive = !additive;
              if (additive) {
                tool = 'Select';
                notify('Tap notes or events to toggle selection');
              }
            }}>Add</button
          >
        </div>
        <div class="fill"></div>
        <div class="right">
          {#if !sidebar}<button aria-label="Panels" onclick={() => open('Windows')}
              ><Icon name="more" /></button
            >{/if}
          <button aria-label="Preview" onclick={() => (expanded = true)}
            ><Icon name="preview" /><span class="wide">Preview</span></button
          ><i></i>
          <label class="line"
            >L{line + 1}<Icon name="down" />
            <select
              disabled={busy}
              aria-label="Judge line"
              value={line}
              onchange={(e) => switchLine(Number(e.currentTarget.value))}
            >
              {#each doc.lines as item, i}<option value={i}
                  >L{i + 1} · {item.name || 'Line ' + (i + 1)}</option
                >{/each}
            </select>
          </label>
          <button
            aria-label="Properties"
            title="Expand properties"
            aria-pressed={large && sidebar}
            onclick={() => {
              large = !sidebar || !large;
              sidebar = true;
            }}><Icon name="options" /></button
          >
          <button aria-label="Toggle sidebar" aria-pressed={sidebar} onclick={() => (sidebar = !sidebar)}
            ><Icon name="panel" /></button
          >
        </div>
      {/if}
    </footer>
    <div id="status">
      <span>{sec.toFixed(2)} s</span><span>Beat {beat.toFixed(2)}</span><span
        >BPM {Number(tempo.toFixed(2))}</span
      ><i></i>
      <span
        >{event
          ? 'Selected  L' +
            (line + 1) +
            ' · ' +
            channels[channel] +
            '   ' +
            fmt(event.beat) +
            ' – ' +
            fmt(event.until)
          : pick
            ? 'Selected  L' + (line + 1) + ' · ' + kinds[pick.kind - 1] + ' ' + (pick.id + 1)
            : batchLabel
              ? batchLabel + ' selected'
              : tool}</span
      >
      <div class="fill"></div>
      <span>Snap 1/{grid}</span><i></i><span>{columns} columns</span>
    </div>
    {#if modal}
      <div class={['cover', { docked, home: modal === 'File' }]} inert={!!discard}>
        {#key modal}<article inert={busy}>
            <div class="row">
              <h2>{modal === 'File' ? 'PhiStudio  /  Projects' : modal === 'Windows' ? 'Panels' : modal}</h2>
              <div class="fill"></div>
              {#if modal === 'File'}<button onclick={() => send({ op: 'close' })}>Exit</button
                >{:else if docked && modal !== 'Windows'}<button
                  aria-label="Panels"
                  onclick={() => open('Windows')}><Icon name="panel" /></button
                >{/if}
              <button aria-label="Close menu" onclick={() => (modal = '')}><Icon name="close" /></button>
            </div>
            {#if modal === 'Bezier' && event}
              <Bezier {event} save={(points) => commit({ op: 'event', index: event!.id, channel, points })} />
            {:else if modal === 'Chart'}
              <Chart
                {doc}
                {line}
                {beat}
                {grid}
                {send}
                activate={(i, at) => {
                  modal = '';
                  if (i !== line) switchLine(i);
                  if (at !== undefined) seek(at);
                }}
              />
            {:else if modal === 'Choose chart' && picker}
              {#each picker.choices as c, index}
                <button class="entry" onclick={() => send({ op: 'activate', key: picker!.key, index })}>
                  <b>{c.name}</b>
                  <div class="fill"></div>
                  <small>{c.format} · {c.notes} notes · {c.events} events</small>
                </button>
                <p>{c.source}{picker.suggested === index ? ' · Suggested' : ''}</p>
              {/each}
            {:else if modal === 'File'}
              <Files {doc} {send} resume={() => (modal = '')} />
            {:else if modal === 'History'}
              <p>{doc.chart.cursor} / {doc.chart.history.length} · Select a step to return to its state.</p>
              {#each history as { label, applied, cursor }}
                <button
                  class="entry"
                  disabled={cursor === doc.chart.cursor}
                  onclick={() => send({ op: 'history', cursor })}
                >
                  <small>{cursor}</small>{label}
                  <div class="fill"></div>
                  <small>{cursor === doc.chart.cursor ? 'Current' : applied ? 'Undo to' : 'Redo to'}</small>
                </button>
              {/each}
              <button
                class="entry"
                disabled={!doc.chart.cursor}
                onclick={() => send({ op: 'history', cursor: 0 })}>Start of history</button
              >
            {:else if modal === 'Creation defaults' || modal === 'Preview settings'}
              <Settings bind:editor page={modal} />
            {:else if modal === 'Windows'}
              <div class="pair">
                {#each ['Grid', 'Tools', 'Edit', 'Transport', 'Visible tracks'] as page}<button
                    onclick={() => open(page)}>{page}</button
                  >{/each}
                <button onclick={() => open('History')}>History</button>
                <button onclick={() => open('Preview settings')}>Preview settings</button>
                <button onclick={() => open('Creation defaults')}>Creation defaults</button>
                <button onclick={() => open('Audio')}>Audio</button>
                <button onclick={() => open('Chart')}>Chart settings</button>
                <button
                  onclick={() => {
                    toggleEvents();
                    modal = '';
                  }}>{events ? 'Hide' : 'Show'} events</button
                >
                <button
                  onclick={() => {
                    sidebar = !sidebar;
                    modal = '';
                  }}>{sidebar ? 'Hide' : 'Show'} inspector</button
                >
                <button
                  aria-label="Switch theme"
                  onclick={() => {
                    light = !light;
                    modal = '';
                  }}><Icon name="theme" />{light ? 'Dark' : 'Light'} theme</button
                >
                <button
                  onclick={() => {
                    expanded = !expanded;
                    modal = '';
                  }}>{expanded ? 'Editor' : 'Full preview'}</button
                >
              </div>
            {:else if modal === 'Grid'}
              <label class="field"
                >Snap<select aria-label="Snap" bind:value={grid}
                  >{#each [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64] as d}<option value={d}>1/{d}</option
                    >{/each}</select
                ></label
              >
              <label class="field"
                >Columns<select aria-label="Columns" bind:value={columns}
                  >{#each [3, 5, 7, 9, 11, 13, 17, 21, 25, 33] as n}<option value={n}>{n}</option
                    >{/each}</select
                ></label
              >
              <label class="field"
                >Scroll {fmt(scrollSpeed)}×<input
                  aria-label="Scroll speed"
                  type="range"
                  min="0.25"
                  max="3"
                  step="0.05"
                  bind:value={scrollSpeed}
                /></label
              >
              <label class="track"><input type="checkbox" bind:checked={snapX} />Snap X to columns</label>
              <label class="field"
                >Camera X<input
                  type="number"
                  value={camera}
                  min="-9325"
                  max="9325"
                  step="1"
                  onchange={(e) => {
                    pan(e.currentTarget.valueAsNumber || 0);
                    e.currentTarget.value = String(camera);
                  }}
                /></label
              >
              <label class="track"
                ><input type="checkbox" bind:checked={lock} />Lock horizontal scrolling</label
              >
              <div class="pair">
                <button disabled={zoom >= 32} onclick={() => (zoom = Math.min(32, zoom * 2))}>Zoom out</button
                >
                <button disabled={zoom <= 2} onclick={() => (zoom = Math.max(2, zoom / 2))}>Zoom in</button>
              </div>
              <Settings bind:editor page={modal} />
              <p>{fmt(zoom)} beats visible · {columns} columns</p>
            {:else if modal === 'Edit' || modal === 'Tools'}
              <Tools
                edit={modal === 'Edit'}
                {doc}
                {marked}
                {beat}
                {grid}
                {line}
                {layer}
                {camera}
                {apply}
                {selectScope}
                close={() => (modal = '')}
                clear={() => {
                  select(null);
                  modal = '';
                }}
                act={(action) => {
                  modal = '';
                  commit(action);
                }}
              />
            {:else if modal === 'Visible tracks'}
              <div class="pair">
                {#each channels as name, i}
                  <label class="track"
                    ><input
                      type="checkbox"
                      checked={visible.includes(i)}
                      disabled={visible.length === 1 && visible[0] === i}
                      onchange={() => toggleChannel(i)}
                    />{name}</label
                  >
                {/each}
                <button
                  disabled={visible.length === channels.length}
                  onclick={() => (visible = channels.map((_, i) => i))}>Show all</button
                >
              </div>
              <p>Use Windows to hide the whole event grid.</p>
            {:else if modal === 'Audio'}
              <p>
                {doc.media.music || 'No music'}{#if media?.duration}
                  · {timecode(media.duration)}{/if}
              </p>
              <label class="field"
                >Music {musicVolume}%<input
                  aria-label="Music volume"
                  type="range"
                  min="0"
                  max="100"
                  bind:value={musicVolume}
                /></label
              >
              <label class="field"
                >Hits {hitsVolume}%<input
                  aria-label="Hits volume"
                  type="range"
                  min="0"
                  max="100"
                  bind:value={hitsVolume}
                /></label
              >
              <label class="track"
                ><input type="checkbox" bind:checked={showWave} />Waveform on note grid</label
              >
              <p>Music offset {fmt(doc.media.offset * 1000)} ms · Background {doc.media.image || 'none'}</p>
              <Settings bind:editor page={modal} />
              {#if media?.warning}<p>{media.warning}</p>{/if}
            {:else if modal === 'Transport'}
              <div class="row">
                <button onclick={() => move(0)}><Icon name="start" />Start</button>
                <button aria-label="Previous step" onclick={() => seek(beat - 1 / grid)}
                  ><Icon name="left" /></button
                >
                <span>Beat {fmt(beat)}</span>
                <button aria-label="Next step" onclick={() => seek(beat + 1 / grid)}
                  ><Icon name="right" /></button
                >
              </div>
              <div class="pair">
                <button onclick={() => open('Grid')}>Grid & zoom</button>
                <button onclick={() => open('Audio')}>Audio</button>
                <button
                  onclick={() => {
                    choose('Select');
                    zoom = 7.82;
                    columns = 21;
                    snapX = true;
                    scrollSpeed = 1;
                    grid = 4;
                    large = false;
                    events = true;
                    sidebar = true;
                    lock = false;
                    camera = 0;
                    visible = channels.map((_, i) => i);
                    additive = false;
                    overlay = false;
                  }}>Reset view</button
                >
              </div>
            {/if}
          </article>{/key}
      </div>
    {/if}
    {#if discard}
      <div class="cover">
        <article>
          <h2>Discard unsaved edits?</h2>
          <p>Cancel and use Save to keep a copy of your changes.</p>
          <div class="pair">
            <button onclick={() => (discard = null)}>Cancel</button><button
              onclick={() => discard && send(discard, true)}>Discard</button
            >
          </div>
        </article>
      </div>
    {/if}
  {:else}<div class="loading">Opening PhiStudio…</div>{/if}
  {#if toast || progress}<div class="toast">{progress ? 'Working…' : toast}</div>{/if}
</main>
