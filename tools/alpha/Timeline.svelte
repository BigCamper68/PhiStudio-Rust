<script lang="ts">
  import { navigation, type ViewControls } from './navigation';
  import { onMount } from 'svelte';
  import {
    hues,
    kinds,
    position,
    seconds,
    type State,
    type Controls,
    type MediaReport,
    type Selection,
    type Group,
    eventSet,
    emptyGroup,
    type Action,
    type Note,
    type Interval,
  } from './model';
  let {
    events = false,
    viewControls,
    editor,
    columns,
    snapX,
    scrollSpeed,
    wave,
    doc,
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
    commit: send,
    group,
  }: {
    events?: boolean;
    viewControls: () => ViewControls;
    editor: Controls;
    columns: number;
    snapX: boolean;
    scrollSpeed: number;
    wave?: MediaReport;
    doc: State;
    line: number;
    tracks: Interval[][];
    beat: number;
    selection: Selection;
    box: Group;
    marked: Group;
    grid: number;
    zoom: number;
    light: boolean;
    busy: boolean;
    tool: string;
    lock: boolean;
    camera: number;
    pan: (x: number) => void;
    visible: number[];
    additive: boolean;
    overlay: boolean;
    select: (s: Selection) => void;
    seek: (beat: number) => void;
    pause: () => void;
    commit: (a: Action) => void;
    group: (ids: Group) => void;
  } = $props();
  function commit(action: Action) {
    send({ ...action, gesture: true });
  }
  let canvas: HTMLCanvasElement;
  let w = $state(0),
    h = $state(0),
    loaded = $state(false);
  let images: HTMLImageElement[] = [];
  const notes = $derived(doc.lines[line].notes);
  const left = 39,
    head = $derived(h * 0.845),
    step = $derived(h / zoom);
  const span = $derived(Math.max(1, w - left - 9)),
    baseWidth = $derived((Math.max(26, span * 0.149) * editor.width) / 46),
    cell = $derived((w - 14) / visible.length);
  const noteWidth = (n: Note) => Math.min(w * 8, Math.max(2, Math.abs(n.size) * baseWidth));
  const clip = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));
  const snap = (b: number) => Math.max(0, Math.round(b * grid) / grid);
  const X = (n: number) => left + (0.5 + (n - camera) / 1350) * span;
  const Y = (b: number) => head - (b - beat) * step;
  const lane = $derived(1350 / (columns - 1));
  const snappedX = (dx: number) => (snapX ? Math.round(dx / lane) * lane : Math.round(dx));
  const column = (v: number) => clip(snappedX(((v - left) / span) * 1350), 0, 1350) - 675 + camera;
  const shot = (v: number) => snap(beat + (head - v) / step);
  type Gesture = {
    pointer: number;
    ox: number;
    oy: number;
    origin: number;
    camera: number;
    additive: boolean;
    movingX?: boolean;
    movingY?: boolean;
    axis?: 'x' | 'y';
    channel: number;
    mode: string;
    moved: boolean;
    note?: Note;
    ev?: Interval;
    at: number;
    px: number;
    py: number;
    revision: number;
  };
  let gesture: Gesture | undefined;
  const noteIds = $derived(new Set(box.notes));
  const eventIds = $derived(eventSet(box));
  let shift = $state.raw<{ beats: number; x: number } | null>(null);
  let erasing = $state.raw<Group | null>(null);
  const erasedNotes = $derived(new Set(erasing?.notes));
  const erasedEvents = $derived(eventSet(erasing ?? emptyGroup()));
  function sweep(x1: number, y1: number, x2: number, y2: number) {
    const hits = erasing ?? emptyGroup();
    const min = Math.min(y1, y2) - 6,
      max = Math.max(y1, y2) + 6;
    // Intersect the whole stroke segment, including fast swipes between pointer events.
    function crosses(left: number, right: number, top: number, bottom: number) {
      if (top > max || bottom < min) return false;
      const t = (x: number) => clip((x - x1) / (x2 - x1), 0, 1);
      if (Math.max(x1, x2) < left || Math.min(x1, x2) > right) return false;
      if (x1 === x2) return true;
      const a = y1 + t(left) * (y2 - y1),
        b = y1 + t(right) * (y2 - y1);
      return Math.min(a, b) <= bottom + 6 && Math.max(a, b) >= top - 6;
    }
    if (events) {
      const ids = eventSet(hits);
      visible.forEach((ch, i) => {
        const l = 7 + i * cell;
        for (const n of tracks[ch] ?? []) if (crosses(l, l + cell, Y(n.until), Y(n.beat))) ids[ch].add(n.id);
      });
      erasing = {
        notes: [],
        events: ids.flatMap((set, ch) => [...set].map((id) => [ch, id] as [number, number])),
      };
    } else {
      const ids = new Set(hits.notes);
      for (const n of notes) {
        const x = X(n.x),
          nw = noteWidth(n);
        if (crosses(x - nw / 2 - 3, x + nw / 2 + 3, Y(n.end), Y(n.beat))) ids.add(n.id);
      }
      erasing = { notes: [...ids], events: [] };
    }
  }
  let ghost = $state.raw<Note | null>(null),
    shadow = $state.raw<Interval | null>(null);
  let rect = $state<number[] | null>(null),
    ghostChannel = $state(0);
  // Keep the drop position on screen while the asynchronous editor commits the gesture.
  $effect(() => {
    if (!busy && !gesture) {
      ghost = null;
      shadow = null;
      shift = null;
      erasing = null;
    }
  });
  function paint() {
    if (!w || !h || !loaded) return;
    const g = canvas.getContext('2d')!;
    g.setTransform(devicePixelRatio, 0, 0, devicePixelRatio, 0, 0);
    const dark = light ? '#f7f8fa' : '#191a1c',
      fg = light ? '#172434' : '#edf1f3';
    const base = light ? '#dce2e7' : '#292b2e',
      major = light ? '#aab6c2' : '#414346';
    const stroke = (x: number, y: number, a: number, b: number, c: string, width = 1) => {
      g.beginPath();
      g.strokeStyle = c;
      g.lineWidth = width;
      g.moveTo(x, y);
      g.lineTo(a, b);
      g.stroke();
    };
    const fill = (x: number, y: number, a: number, b: number, c: string) => {
      g.fillStyle = c;
      g.fillRect(x, y, a, b);
    };
    function text(px: number, py: number, value: string, align: CanvasTextAlign = 'center', maxWidth = w) {
      g.font = '11px Studio, sans-serif';
      g.textAlign = align;
      g.fillStyle = fg;
      g.fillText(value, px, py, maxWidth);
    }
    fill(0, 0, w, h, dark);
    if (!events) {
      fill(0, 0, left, h, light ? '#edf1f4' : '#1d1e20');
      if (wave?.duration && wave.peaks.length) {
        // Use the time at each row, so BPM changes and signed audio offsets
        // remain aligned with the same clip used by native playback.
        const bin = (y: number) =>
          Math.floor(
            ((seconds(doc, beat + (head - y) / step) + doc.media.offset) * wave!.peaks.length) /
              wave!.duration
          );
        let last = bin(0);
        g.fillStyle = light ? '#dce4ec' : '#23292e';
        for (let y = 0; y < h; y++) {
          const first = bin(y + 1);
          let peak = 0;
          for (let i = Math.max(first, 0); i <= Math.min(last, wave.peaks.length - 1); i++)
            peak = Math.max(peak, wave.peaks[i]);
          const width = (span * 0.85 * peak) / 255;
          if (width) g.fillRect(left + (span - width) / 2, y, width, 1);
          last = first;
        }
      }
      for (let i = 0; i < columns; i++) {
        const px = X(camera - 675 + i * lane);
        stroke(px, 0, px, h, i === (columns - 1) / 2 ? major : base);
      }
    } else for (let i = 0; i <= visible.length; i++) stroke(7 + cell * i, 0, 7 + cell * i, h, major, 0.7);
    if (!events) {
      for (const x of [-675, 675])
        if (X(x) >= left && X(x) <= w - 8) stroke(X(x), 0, X(x), h, light ? '#536375' : '#939ba4', 1.6);
    }
    const div = editor.minor && step / grid >= 5 ? grid : 1;
    const stride = 2 ** Math.max(0, Math.ceil(Math.log2(16 / step)));
    // Keep glyphs in the draw list until the canvas has clipped their last pixels.
    const first = Math.max(0, Math.floor((beat - (h + 12 - head) / step) * div));
    const last = Math.ceil((beat + (head + 12) / step) * div);
    for (let i = first; i <= last; i++) {
      const b = i / div,
        y = Y(b),
        whole = i % div === 0;
      stroke(events ? 7 : left, y, w - (events ? 7 : 9), y, whole ? major : base, whole ? 1 : 0.75);
      if (!events && editor.labels && whole && b % stride === 0)
        text(left - 5, y + 4, String(b), 'right', 31);
    }
    stroke(events ? 0 : left, head, w, head, fg, 1.3);
    function drawNote(n: Note, active = false, grouped = false) {
      if (grouped && shift)
        n = { ...n, beat: n.beat + shift.beats, end: n.end + shift.beats, x: n.x + shift.x };
      const bottom = Y(n.beat),
        top = Y(n.end),
        px = X(n.x),
        nw = noteWidth(n),
        img = images[n.kind - 1];
      if (top > h + 12 || bottom < -12 || px + nw / 2 < left || px - nw / 2 > w || !img) return;
      const height =
        n.kind === 2 ? bottom - top + 5 : Math.max(3, (baseWidth * img.naturalHeight) / img.naturalWidth);
      g.drawImage(img, px - nw / 2, n.kind === 2 ? top - 2.5 : bottom - height / 2, nw, height);
      if (n.fake) {
        fill(px - 4, bottom - 6, 9, 12, dark);
        text(px, bottom + 4, 'F');
      }
      if (n.above !== 1) {
        g.beginPath();
        g.arc(px + nw / 2 + 5, bottom, 2.7, 0, Math.PI * 2);
        g.fillStyle = fg;
        g.fill();
      }
      if (active) {
        g.strokeStyle = fg;
        g.lineWidth = 1.3;
        g.strokeRect(px - nw / 2 - 2, top - 7, nw + 4, bottom - top + 14);
        if (n.kind === 2)
          for (const y of [top, bottom]) {
            g.beginPath();
            g.arc(px, y, 4, 0, 7);
            g.fillStyle = fg;
            g.fill();
          }
      }
    }
    function drawEvent(n: Interval, ch: number, active: boolean) {
      const grouped = eventIds[ch].has(n.id);
      if (grouped && shift) n = { ...n, beat: n.beat + shift.beats, until: n.until + shift.beats };
      active ||= grouped;
      const top = Y(n.until),
        bottom = Y(n.beat);
      if (top > h + 12 || bottom < -12) return;
      const l = 7 + visible.indexOf(ch) * cell + 4,
        width = cell - 8;
      const color = (light ? ['#216282', '#475eac', '#ae415f', '#996423', '#5c6572'] : hues)[ch];
      const p = (v: number) =>
        l + width * clip(ch === 3 ? v / 300 : ch === 4 ? v / 5 : 0.5 + v / [1000, 600, 90][ch], 0.06, 0.94);
      fill(l, top, width, bottom - top, color + (active ? '38' : '16'));
      g.strokeStyle = active ? color : color + '69';
      g.lineWidth = active ? 1.25 : 0.75;
      g.strokeRect(l, top, width, bottom - top);
      const t0 = seconds(doc, n.beat),
        t1 = seconds(doc, n.until);
      g.beginPath();
      n.samples.forEach((v, i) => {
        const value = n.values?.[i] ?? n.start + ((n.end - n.start) * v) / 10000;
        const y = Y(position(doc, t0 + ((t1 - t0) * i) / (n.samples.length - 1)));
        g.lineTo(p(value), y);
      });
      g.strokeStyle = active ? color : color + 'cd';
      g.lineWidth = active ? 2 : 1.3;
      g.stroke();
      // As in event_grid::paint_interval_labels, layout depends on the full interval.
      // Moving it across the viewport must never reflow its labels.
      const number = (v: number) => (Number.isInteger(v) ? String(v) : v.toFixed(2));
      const duration = (n.until - n.beat) * step;
      if (width >= 18 && duration > 28) {
        g.save();
        g.beginPath();
        g.rect(l, 0, width, h);
        g.clip();
        g.font = '10px Studio, sans-serif';
        g.fillStyle = fg;
        g.textAlign = 'left';
        g.textBaseline = 'top';
        if (width < 65 && duration > 44) {
          g.fillText(number(n.end), l + 4, top + 4, width - 8);
          g.textBaseline = 'bottom';
          g.fillText(number(n.start), l + 4, bottom - 4, width - 8);
        } else {
          g.fillText(number(n.start) + ' → ' + number(n.end), l + 4, top + 4, width - 8);
        }
        g.restore();
      }
      if (active)
        for (const [v, y] of [
          [n.start, bottom],
          [n.end, top],
        ]) {
          g.beginPath();
          g.arc(p(v), y, 4, 0, 7);
          g.fillStyle = fg;
          g.fill();
          g.strokeStyle = dark;
          g.lineWidth = 1;
          g.stroke();
        }
    }
    if (events) {
      visible.forEach((ch) => {
        for (const n of tracks[ch] ?? [])
          if (!erasedEvents[ch].has(n.id) && (selection?.channel !== ch || selection.id !== n.id))
            drawEvent(n, ch, false);
      });
      if (shadow && visible.includes(ghostChannel)) drawEvent(shadow, ghostChannel, true);
      else if (selection && visible.includes(selection.channel)) {
        const n = tracks[selection.channel]?.[selection.id];
        if (n && !erasedEvents[selection.channel].has(n.id)) drawEvent(n, selection.channel, true);
      }
    } else {
      g.save();
      g.beginPath();
      g.rect(left, 0, w - left, h);
      g.clip();
      if (overlay) {
        g.globalAlpha = 0.25;
        doc.lines.forEach((l, i) => {
          if (i !== line) for (const n of l.notes) drawNote(n);
        });
        g.globalAlpha = 1;
      }

      // Keep the dragged note above all overlapping notes before and after the acknowledgement.
      const foreground = ghost ?? (selection?.channel === -1 ? notes[selection.id] : undefined);
      for (const n of notes)
        if (n.id !== foreground?.id && !erasedNotes.has(n.id))
          drawNote(n, noteIds.has(n.id), noteIds.has(n.id));
      if (foreground && !erasedNotes.has(foreground.id)) drawNote(foreground, true);
      g.restore();
    }
    if (rect) {
      const [a, b, c, d] = rect;
      fill(a, b, c - a, d - b, '#79bbdf24');
      g.strokeStyle = fg;
      g.strokeRect(a, b, c - a, d - b);
    }
    // A continuous beat readout belongs to the playhead, independent of ruler ticks.
    if (!events) {
      fill(1, head - 10, left - 1, 20, fg);
      g.font = '11px Studio, sans-serif';
      g.textAlign = 'center';
      g.fillStyle = dark;
      g.fillText(beat.toFixed(1), left / 2, head + 4, left - 5);
    }
  }
  onMount(() => {
    const ro = new ResizeObserver(() => {
      w = canvas.clientWidth;
      h = canvas.clientHeight;
      canvas.width = Math.round(w * devicePixelRatio);
      canvas.height = Math.round(h * devicePixelRatio);
      paint();
    });
    ro.observe(canvas);
    images = window.noteSkin.map((src) => {
      let img = new Image();
      img.src = src;
      return img;
    });
    Promise.all(images.map((img) => img.decode())).then(() => (loaded = true));
    document.fonts.ready.then(paint);
    const nav = navigation(canvas, {
      get: () => viewControls(),
      cancel: cancelDraft,
      start: (fn) => (resume = fn),
    });
    return () => {
      ro.disconnect();
      nav.destroy();
    };
  });
  $effect(paint);

  let resume = () => {};
  function cancelDraft() {
    gesture = undefined;
    ghost = null;
    shadow = null;
    shift = null;
    erasing = null;
    rect = null;
  }
  function down(e: PointerEvent) {
    if (busy || gesture || !e.isPrimary || e.button !== 0) return;
    pause();
    const a = e.offsetX,
      b = e.offsetY,
      ch = events ? visible[clip(Math.floor((a - 7) / cell), 0, visible.length - 1)] : -1;
    const at = shot(b);
    const g: Gesture = {
      pointer: e.pointerId,
      ox: a,
      oy: b,
      px: a,
      py: b,
      origin: beat,
      camera,
      additive: additive || e.shiftKey || e.ctrlKey || e.metaKey,
      at,
      channel: ch,
      mode: 'scroll',
      moved: false,
      revision: doc.revision,
    };
    if (events && tool === 'Event') {
      g.mode = 'event';
      ghostChannel = ch;
    } else if ((events || a > left) && tool === 'Box') {
      g.mode = 'box';
    } else if ((events || a > left) && tool === 'Erase') {
      g.mode = 'erase';
      sweep(a, b, a, b);
    } else if (!events && a > left && kinds.includes(tool)) {
      g.mode = tool === 'Hold' ? 'add' : 'place';
    } else if (events || a > left) {
      let best = 16;
      if (events) {
        for (const n of tracks[ch] ?? []) {
          const d = Math.max(0, Y(n.until) - b, b - Y(n.beat));
          // The selected handle wins at a shared boundary.
          if (
            selection?.channel === ch &&
            selection.id === n.id &&
            Math.min(Math.abs(Y(n.until) - b), Math.abs(Y(n.beat) - b)) < 11
          ) {
            g.ev = n;
            break;
          }
          if (d < best) {
            best = d;
            g.ev = n;
          }
        }
      } else
        for (const n of notes) {
          const d = Math.hypot(
            Math.max(0, Math.abs(a - X(n.x)) - noteWidth(n) / 2),
            Math.max(0, Y(n.end) - b, b - Y(n.beat))
          );
          if (d < best || (d === best && selection?.channel === -1 && selection.id === n.id)) {
            best = d;
            g.note = n;
          }
        }
      const hit = g.ev ?? g.note;
      if (hit) {
        const top = Y(g.ev?.until ?? g.note!.end),
          bottom = Y(hit.beat);
        const edge = Math.min(11, (bottom - top) * 0.34);
        const resize = g.ev || g.note?.kind === 2;
        const inGroup = g.note ? noteIds.has(hit.id) : eventIds[ch].has(hit.id);
        g.mode = g.additive
          ? 'toggle'
          : inGroup
            ? 'shift'
            : resize && b <= top + edge
              ? 'end'
              : resize && b >= bottom - edge
                ? 'start'
                : 'move';
        ghostChannel = ch;
        if (!inGroup && g.mode !== 'toggle' && (selection?.channel !== ch || selection.id !== hit.id))
          g.mode = 'scroll';
      }
    }
    gesture = g;
    canvas.setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    const g = gesture;
    if (!g || g.pointer !== e.pointerId) return;
    const dx = e.offsetX - g.ox,
      dy = e.offsetY - g.oy;
    if (!g.moved && Math.hypot(dx, dy) < 5) return;
    g.moved = true;
    if (g.mode === 'erase') sweep(g.px, g.py, e.offsetX, e.offsetY);
    g.px = e.offsetX;
    g.py = e.offsetY;
    if (g.mode === 'place' || g.mode === 'toggle') g.mode = 'scroll';
    if (g.mode === 'scroll') {
      if (!g.axis) {
        if (Math.abs(dy) > 8 && Math.abs(dy) >= Math.abs(dx) * 0.6) g.axis = 'y';
        else if (!events && g.ox > left && !lock && Math.abs(dx) > 18 && Math.abs(dx) > Math.abs(dy) * 2)
          g.axis = 'x';
        else return;
      }
      if (g.axis === 'x') {
        if (!lock) pan(g.camera - (dx / span) * 1350);
      } else seek(g.origin + (dy * scrollSpeed) / step);
    } else if (g.mode === 'box') rect = [g.ox, g.oy, g.px, g.py];
    else if (g.mode === 'erase') return;
    else if (g.mode === 'shift') {
      const xs = box.notes.map((id) => notes[id].x);
      const xmin = Math.min(...xs),
        xmax = Math.max(...xs);
      let x = events || Math.abs(dx) < 5 ? 0 : snappedX((dx / span) * 1350);
      if (!camera && xs.length && xmin >= -675 && xmax <= 675) x = clip(x, -675 - xmin, 675 - xmax);
      const earliest = Math.min(
        ...box.notes.map((id) => notes[id].beat),
        ...box.events.map(([ch, id]) => tracks[ch][id].beat)
      );
      shift = {
        beats: Math.max(-Math.floor(earliest * grid + 1e-7) / grid, Math.round((-dy / step) * grid) / grid),
        x,
      };
    } else if (g.mode === 'add') {
      const kind = kinds.indexOf(tool) + 1;
      const target = shot(g.py);
      ghost = {
        id: -1,
        kind,
        begin: '',
        finish: '',
        size: editor.note.size,
        speed: editor.note.speed,
        alpha: editor.note.alpha,
        fake: !!editor.note.is_fake,
        visible: editor.note.visible_time,
        offset: editor.note.y_offset,
        area: null,
        tint: null,
        x: column(g.px),
        beat: kind === 2 ? Math.min(g.at, target) : target,
        above: editor.note.above,
        end: kind === 2 ? (g.at === target ? g.at + 1 / grid : Math.max(g.at, target)) : target,
      };
    } else if (g.mode === 'event') {
      shadow = {
        id: -1,
        beat: g.at,
        until: Math.max(g.at + 1 / grid, shot(g.py)),
        begin: '',
        finish: '',
        left: 0,
        right: 1,
        linkGroup: 0,
        bezier: null,
        start: 0,
        end: 0,
        easing: 1,
        custom: false,
        values: null,
        linked: false,
        samples: [0, 10000],
      };
    } else if (g.note) {
      const n = g.note;
      g.movingX ||= Math.abs(dx) >= 5;
      g.movingY ||= Math.abs(dy) >= 5;
      // Keep at least one valid start tick strictly below the fixed endpoint.
      const at =
        g.mode === 'start'
          ? Math.min(Math.max(0, (Math.ceil(n.end * grid - 1e-7) - 1) / grid), snap(n.beat - dy / step))
          : g.mode === 'end' || !g.movingY
            ? n.beat
            : snap(n.beat - dy / step);
      ghost = {
        ...n,
        beat: at,
        x:
          g.mode !== 'move' || !g.movingX
            ? n.x
            : clip(
                n.x + snappedX((dx / span) * 1350),
                Math.min(n.x, camera - 675),
                Math.max(n.x, camera + 675)
              ),
        end:
          g.mode === 'start'
            ? n.end
            : g.mode === 'end'
              ? Math.max(at + 1 / grid, at + snap(n.end - n.beat - dy / step))
              : at + (n.end - n.beat),
      };
    } else if (g.ev) {
      const n = g.ev,
        at = g.mode === 'end' ? n.beat : snap(n.beat - dy / step);
      shadow = {
        ...n,
        beat: at,
        until:
          g.mode === 'start' ? n.until : g.mode === 'end' ? snap(n.until - dy / step) : at + n.until - n.beat,
      };
    }
  }
  function release(e: PointerEvent) {
    const g = gesture;
    if (!g || g.pointer !== e.pointerId) return;
    if (e.type === 'pointerup' && (e.offsetX !== g.px || e.offsetY !== g.py)) move(e);
    gesture = undefined;
    const n = ghost,
      v = shadow;
    if (e.type !== 'pointerup' || busy || doc.revision !== g.revision) {
      ghost = null;
      shadow = null;
      shift = null;
      erasing = null;
    }
    rect = null;
    if (busy || doc.revision !== g.revision) return;
    if (e.type !== 'pointerup') {
      if (g.mode === 'scroll') {
        pan(g.camera);
        seek(g.origin);
      }
      return;
    }
    const ids = new Set(g.additive ? marked.notes : []);
    const rows = eventSet(g.additive ? marked : emptyGroup());
    const finish = () =>
      group({
        notes: [...ids],
        events: rows.flatMap((set, ch) => [...set].map((id) => [ch, id] as [number, number])),
      });
    if (g.mode === 'toggle' && !g.moved) {
      const item = g.note ?? g.ev!;
      const set = g.note ? ids : rows[g.channel];
      if (!set.delete(item.id)) set.add(item.id);
      finish();
    } else if (g.mode === 'shift') {
      if (shift && (shift.beats || shift.x))
        commit({ op: 'tool', ...box, command: { name: 'shift', ...shift } });
      else {
        shift = null;
        if (!g.moved) select({ channel: g.channel, id: (g.note ?? g.ev!).id });
      }
    } else if (g.mode === 'scroll') {
      if (!g.moved) {
        const hit = g.note ?? g.ev;
        if (hit) {
          select({ channel: g.channel, id: hit.id });
          return;
        }
        if (events || g.ox > left) select(null);
      }
      resume();
    } else if (g.mode === 'add' || g.mode === 'place') {
      commit({
        op: 'add',
        kind: kinds.indexOf(tool) + 1,
        x: n?.x ?? column(g.ox),
        beat: n?.beat ?? g.at,
        length: n ? n.end - n.beat : 1 / grid,
      });
    } else if (g.mode === 'event') {
      commit({ op: 'event', channel: g.channel, beat: g.at, until: v?.until ?? g.at + 1 });
    } else if (g.mode === 'erase') {
      if (erasing && (erasing.notes.length || erasing.events.length))
        commit({ op: 'tool', ...erasing, command: { name: 'delete' } });
      else erasing = null;
    } else if (g.mode === 'box') {
      const l = Math.min(g.ox, g.px),
        r = Math.max(g.ox, g.px),
        t = Math.min(g.oy, g.py),
        b = Math.max(g.oy, g.py);
      if (events) {
        visible.forEach((ch, i) => {
          const left = 7 + i * cell;
          if (left + cell < l || left > r) return;
          for (const n of tracks[ch] ?? []) if (Y(n.until) <= b && Y(n.beat) >= t) rows[ch].add(n.id);
        });
      } else {
        for (const n of notes)
          if (X(n.x) >= l && X(n.x) <= r && Y(n.end) <= b && Y(n.beat) >= t) ids.add(n.id);
      }
      finish();
    } else if (n && g.note) {
      const patch: Action = { op: 'edit', index: n.id };
      if (n.x !== g.note.x) patch.x = n.x;
      if (n.beat !== g.note.beat) patch.beat = n.beat;
      if (g.mode === 'start' && n.beat !== g.note.beat) patch.anchor_end = true;
      if (g.mode === 'end' && n.end !== g.note.end) patch.length = n.end - n.beat;
      if (Object.keys(patch).length > 2) commit(patch);
      else ghost = null;
    } else if (v && g.ev) {
      const patch: Action = { op: 'event', index: v.id, channel: g.channel };
      if (g.mode !== 'end') patch.beat = v.beat;
      if (g.mode !== 'start') patch.until = v.until;
      commit(patch);
    }
  }
</script>

<canvas
  aria-label={events ? 'Event timeline' : 'Note timeline'}
  bind:this={canvas}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={release}
  onpointercancel={release}
  onlostpointercapture={release}
></canvas>
