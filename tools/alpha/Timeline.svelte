<script lang="ts">
  import { onMount } from 'svelte';
  import {
    hues,
    kinds,
    fmt,
    position,
    seconds,
    type State,
    type Selection,
    type Action,
    type Note,
    type Interval,
  } from './model';
  let {
    events = false,
    doc,
    line,
    tracks,
    beat,
    selection,
    box,
    grid,
    zoom,
    light,
    busy,
    tool,
    lock,
    x,
    overlay,
    select,
    seek,
    pause,
    commit,
    group,
  }: {
    events?: boolean;
    doc: State;
    line: number;
    tracks: Interval[][];
    beat: number;
    selection: Selection;
    box: number[];
    grid: number;
    zoom: number;
    light: boolean;
    busy: boolean;
    tool: string;
    lock: boolean;
    x: number;
    overlay: boolean;
    select: (s: Selection) => void;
    seek: (beat: number) => void;
    pause: () => void;
    commit: (a: Action) => void;
    group: (ids: number[]) => void;
  } = $props();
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
    nw = $derived(Math.max(26, span * 0.149)),
    cell = $derived((w - 14) / 5);
  const clip = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));
  const snap = (b: number) => Math.max(0, Math.round(b * grid) / grid);
  const X = (n: number) => left + (0.5 + clip(n, -675, 675) / 1350) * span;
  const Y = (b: number) => head - (b - beat) * step;
  const column = (v: number) => clip(Math.round(((v - left) / span) * 20), 0, 20) * 67.5 - 675;
  const shot = (v: number) => snap(beat + (head - v) / step);
  type Gesture = {
    pointer: number;
    ox: number;
    oy: number;
    origin: number;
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
  let ghost = $state.raw<Note | null>(null),
    shadow = $state.raw<Interval | null>(null);
  let rect = $state<number[] | null>(null),
    ghostChannel = $state(0);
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
    function text(px: number, py: number, value: string, align: CanvasTextAlign = 'center') {
      g.font = '11px Studio, sans-serif';
      g.textAlign = align;
      g.fillStyle = fg;
      g.fillText(value, px, py);
    }
    fill(0, 0, w, h, dark);
    if (!events) {
      fill(0, 0, left, h, light ? '#edf1f4' : '#1d1e20');
      for (let i = 0; i < 21; i++)
        stroke(X((i - 10) * 67.5), 0, X((i - 10) * 67.5), h, i === 10 ? major : base);
      if (lock) stroke(X(x), 0, X(x), h, light ? '#51748b' : '#688a9c');
    } else for (let i = 0; i <= 5; i++) stroke(7 + cell * i, 0, 7 + cell * i, h, major, 0.7);
    const div = step / grid >= 5 ? grid : 1;
    for (let i = Math.max(0, Math.floor((beat - zoom * 0.16) * div)); i <= (beat + zoom * 0.85) * div; i++) {
      const b = i / div,
        y = Y(b),
        whole = i % div === 0;
      stroke(events ? 7 : left, y, w - (events ? 7 : 9), y, whole ? major : base, whole ? 1 : 0.75);
      if (!events && whole && Math.abs(head - y) > 14 && (step > 21 || b % 2 === 0))
        text(26, y + 4, String(b), 'right');
    }
    stroke(events ? 0 : 34, head, w, head, fg, 1.3);
    function drawNote(n: Note, active = false) {
      const bottom = Y(n.beat),
        top = Y(n.end),
        px = X(n.x),
        img = images[n.kind - 1];
      if (top > h + 12 || bottom < -12 || !img) return;
      const height =
        n.kind === 2 ? bottom - top + 5 : Math.max(3, (nw * img.naturalHeight) / img.naturalWidth);
      g.drawImage(img, px - nw / 2, n.kind === 2 ? top - 2.5 : bottom - height / 2, nw, height);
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
    const selectedEvent =
      selection && selection.channel >= 0 ? tracks[selection.channel]?.[selection.id] : undefined;
    function drawEvent(n: Interval, ch: number, active: boolean, previous?: Interval) {
      const top = Y(n.until),
        bottom = Y(n.beat);
      if (top > h + 8 || bottom < -8) return;
      const l = 7 + ch * cell + 4,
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
      if (bottom - top > 24 && width > 27) {
        for (const [v, y] of [
          [n.start, bottom - 7],
          [n.end, top + 14],
        ]) {
          if (y < 8 || y > h || (!active && n.start === n.end && y === top + 14 && bottom <= h)) continue;
          if (
            !active &&
            y === bottom - 7 &&
            previous?.until === n.beat &&
            previous.end === n.start &&
            previous.until - previous.beat > 24 / step &&
            (previous.start !== previous.end || previous === selectedEvent)
          )
            continue;
          if (!active && selection?.channel === ch && y === top + 14 && n.until === selectedEvent?.beat)
            continue;
          const right = p(v) < l + width / 2;
          g.save();
          g.beginPath();
          g.rect(l, top, width, bottom - top);
          g.clip();
          text(right ? l + width - 4 : l + 4, y, fmt(v), right ? 'right' : 'left');
          g.restore();
        }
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
      tracks.forEach((track, ch) => {
        for (const n of track)
          if (selection?.channel !== ch || selection.id !== n.id) drawEvent(n, ch, false, track[n.id - 1]);
      });
      if (shadow) drawEvent(shadow, ghostChannel, true);
      else if (selection && selection.channel >= 0) {
        const n = tracks[selection.channel]?.[selection.id];
        if (n) drawEvent(n, selection.channel, true);
      }
    } else {
      if (overlay) {
        g.globalAlpha = 0.25;
        doc.lines.forEach((l, i) => {
          if (i !== line) for (const n of l.notes) drawNote(n);
        });
        g.globalAlpha = 1;
      }
      const ids = new Set(box);
      for (const n of notes)
        if (!(ghost && n.id === ghost.id))
          drawNote(n, ids.has(n.id) || (selection?.channel === -1 && selection.id === n.id));
      if (ghost) drawNote(ghost, true);
      if (rect) {
        const [a, b, c, d] = rect;
        fill(a, b, c - a, d - b, '#79bbdf24');
        g.strokeStyle = fg;
        g.strokeRect(a, b, c - a, d - b);
      }
      fill(4, head - 9, 31, 18, fg);
      g.font = '11px Studio, sans-serif';
      g.textAlign = 'center';
      g.fillStyle = dark;
      g.fillText(String(Math.floor(beat)), 19, head + 4);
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
    return () => ro.disconnect();
  });
  $effect(paint);

  function down(e: PointerEvent) {
    if (busy || gesture || !e.isPrimary || e.button !== 0) return;
    pause();
    const a = e.offsetX,
      b = e.offsetY,
      ch = events ? clip(Math.floor((a - 7) / cell), 0, 4) : -1;
    const at = shot(b);
    const g: Gesture = {
      pointer: e.pointerId,
      ox: a,
      oy: b,
      px: a,
      py: b,
      origin: beat,
      at,
      channel: ch,
      mode: 'scroll',
      moved: false,
      revision: doc.revision,
    };
    if (events && tool === 'Event') {
      g.mode = 'event';
      ghostChannel = ch;
    } else if (!events && a > left && tool === 'Box') {
      g.mode = 'box';
    } else if (!events && a > left && kinds.includes(tool)) {
      g.mode = 'add';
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
            Math.max(0, Math.abs(a - X(n.x)) - nw / 2),
            Math.max(0, Y(n.end) - b, b - Y(n.beat))
          );
          if (d < best) {
            best = d;
            g.note = n;
          }
        }
      const hit = g.ev ?? g.note;
      if (hit) {
        const top = Y(g.ev?.until ?? g.note!.end),
          bottom = Y(hit.beat);
        g.mode =
          tool === 'Erase'
            ? 'erase'
            : bottom - top > 24 && Math.abs(top - b) < 11
              ? 'end'
              : g.ev && bottom - top > 24 && Math.abs(bottom - b) < 11
                ? 'start'
                : 'move';
        ghostChannel = ch;
        select({ id: hit.id, channel: ch });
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
    g.px = e.offsetX;
    g.py = e.offsetY;
    if (g.mode === 'scroll') seek(g.origin + dy / step);
    else if (g.mode === 'box') rect = [g.ox, g.oy, g.px, g.py];
    else if (g.mode === 'erase') return;
    else if (g.mode === 'add') {
      const kind = kinds.indexOf(tool) + 1;
      ghost = {
        id: -1,
        kind,
        x: lock ? x : column(g.px),
        beat: kind === 2 ? g.at : shot(g.py),
        above: 1,
        end: kind === 2 ? Math.max(g.at + 1 / grid, shot(g.py)) : shot(g.py),
      };
    } else if (g.mode === 'event') {
      shadow = {
        id: -1,
        beat: g.at,
        until: Math.max(g.at + 1 / grid, shot(g.py)),
        start: 0,
        end: 0,
        easing: 1,
        custom: false,
        values: null,
        linked: false,
        samples: [0, 10000],
      };
    } else if (g.note) {
      const n = g.note,
        at = g.mode === 'end' || Math.abs(dy) < 5 ? n.beat : snap(n.beat - dy / step);
      ghost = {
        ...n,
        beat: at,
        x:
          lock || g.mode === 'end' || Math.abs(dx) < 5
            ? n.x
            : clip(Math.round(n.x + (dx / span) * 1350), -675, 675),
        end: g.mode === 'end' ? Math.max(at + 1 / grid, snap(n.end - dy / step)) : at + n.end - n.beat,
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
    gesture = undefined;
    const n = ghost,
      v = shadow;
    ghost = null;
    shadow = null;
    rect = null;
    if (busy || doc.revision !== g.revision) return;
    if (e.type !== 'pointerup') {
      if (g.mode === 'scroll') seek(g.origin);
      return;
    }
    if (g.mode === 'scroll') {
      if (!g.moved) {
        select(null);
        seek(g.at);
      }
    } else if (g.mode === 'add') {
      commit({
        op: 'add',
        kind: kinds.indexOf(tool) + 1,
        x: n?.x ?? (lock ? x : column(g.ox)),
        beat: n?.beat ?? g.at,
        length: n ? n.end - n.beat : 1,
      });
    } else if (g.mode === 'event') {
      commit({ op: 'event', channel: g.channel, beat: g.at, until: v?.until ?? g.at + 1 });
    } else if (g.mode === 'erase' && !g.moved) {
      commit(
        g.ev
          ? { op: 'event', channel: g.channel, index: g.ev.id, remove: true }
          : { op: 'delete', index: g.note!.id }
      );
    } else if (g.mode === 'box') {
      group(
        notes
          .filter(
            (n) =>
              X(n.x) >= Math.min(g.ox, g.px) &&
              X(n.x) <= Math.max(g.ox, g.px) &&
              Y(n.end) <= Math.max(g.oy, g.py) &&
              Y(n.beat) >= Math.min(g.oy, g.py)
          )
          .map((n) => n.id)
      );
    } else if (n && g.note) {
      const patch: Action = { op: 'edit', index: n.id };
      if (n.x !== g.note.x) patch.x = n.x;
      if (n.beat !== g.note.beat) patch.beat = n.beat;
      if (g.mode === 'end') patch.length = n.end - n.beat;
      if (Object.keys(patch).length > 2) commit(patch);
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
