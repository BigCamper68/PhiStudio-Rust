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
    camera: number;
    pan: (x: number) => void;
    visible: number[];
    additive: boolean;
    overlay: boolean;
    select: (s: Selection) => void;
    seek: (beat: number) => void;
    pause: () => void;
    commit: (a: Action) => void;
    group: (ids: number[]) => void;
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
    nw = $derived(Math.max(26, span * 0.149)),
    cell = $derived((w - 14) / visible.length);
  const clip = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));
  const snap = (b: number) => Math.max(0, Math.round(b * grid) / grid);
  const X = (n: number) => left + (0.5 + (n - camera) / 1350) * span;
  const Y = (b: number) => head - (b - beat) * step;
  const column = (v: number) => clip(Math.round(((v - left) / span) * 20), 0, 20) * 67.5 - 675 + camera;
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
  let ghost = $state.raw<Note | null>(null),
    shadow = $state.raw<Interval | null>(null);
  let rect = $state<number[] | null>(null),
    ghostChannel = $state(0);
  // Keep the drop position on screen while the asynchronous editor commits the gesture.
  $effect(() => {
    if (!busy && !gesture) {
      ghost = null;
      shadow = null;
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
      for (let i = 0; i < 21; i++) {
        const px = X(camera + (i - 10) * 67.5);
        stroke(px, 0, px, h, i === 10 ? major : base);
      }
    } else for (let i = 0; i <= visible.length; i++) stroke(7 + cell * i, 0, 7 + cell * i, h, major, 0.7);
    const div = step / grid >= 5 ? grid : 1;
    const stride = 2 ** Math.max(0, Math.ceil(Math.log2(16 / step)));
    const first = Math.max(0, Math.ceil((beat - (h - head) / step) * div - 1e-6));
    for (let i = first; i <= (beat + head / step) * div + 1e-6; i++) {
      const b = i / div,
        y = Y(b),
        whole = i % div === 0;
      stroke(events ? 7 : left, y, w - (events ? 7 : 9), y, whole ? major : base, whole ? 1 : 0.75);
      if (!events && whole && b % stride === 0) {
        const cy = clip(y, 8, h - 8);
        const current = Math.abs(y - head) < Math.min(9, step * 0.45);
        if (current) fill(4, cy - 8, 31, 16, fg);
        g.font = '11px Studio, sans-serif';
        g.fillStyle = current ? dark : fg;
        g.textAlign = current ? 'center' : 'right';
        g.fillText(String(b), current ? 19.5 : 28, cy + 4, 29);
      }
    }
    stroke(events ? 0 : 34, head, w, head, fg, 1.3);
    function drawNote(n: Note, active = false) {
      const bottom = Y(n.beat),
        top = Y(n.end),
        px = X(n.x),
        img = images[n.kind - 1];
      if (top > h + 12 || bottom < -12 || px + nw / 2 < left || px - nw / 2 > w || !img) return;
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
    function drawEvent(n: Interval, ch: number, active: boolean) {
      const top = Y(n.until),
        bottom = Y(n.beat);
      if (top >= h || bottom <= 0) return;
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
      // Pin endpoint captions inside the visible part, including intervals spanning both edges.
      const a = Math.max(0, top),
        b = Math.min(h, bottom),
        room = b - a;
      if (room >= 12 && width >= 18) {
        // At a shared boundary, prefer the selected interval's label.
        const prev = tracks[ch]?.[n.id - 1],
          next = tracks[ch]?.[n.id + 1];
        const focused = selection?.channel === ch ? selection.id : -1;
        const skipStart =
          !active &&
          !shadow &&
          prev?.until === n.beat &&
          prev.end === n.start &&
          (prev.id === focused || prev.start !== prev.end) &&
          Math.min(h, Y(prev.beat)) - bottom >= 28;
        const skipEnd =
          !active &&
          !shadow &&
          next?.beat === n.until &&
          next.start === n.end &&
          next.id === focused &&
          top - Math.max(0, Y(next.until)) >= 28;
        function caption(value: number, center: number) {
          const right = p(value) < l + width / 2;
          text(right ? l + width - 2 : l + 2, center + 3.5, fmt(value), right ? 'right' : 'left', width - 4);
        }
        if (room >= 28 && n.start !== n.end) {
          if (!skipEnd) caption(n.end, a + 8);
          if (!skipStart) caption(n.start, b - 8);
        } else if (skipEnd && !skipStart) caption(n.start, (a + b) / 2);
        else if (skipStart && !skipEnd) caption(n.end, (a + b) / 2);
        else if (n.start !== n.end) {
          text(l + width / 2, (a + b) / 2 + 3.5, fmt(n.start) + '→' + fmt(n.end), 'center', width - 2);
        } else caption(n.start, Math.max(a + 6, b - Math.min(9, room / 2)));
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
          if (selection?.channel !== ch || selection.id !== n.id) drawEvent(n, ch, false);
      });
      if (shadow && visible.includes(ghostChannel)) drawEvent(shadow, ghostChannel, true);
      else if (selection && visible.includes(selection.channel)) {
        const n = tracks[selection.channel]?.[selection.id];
        if (n) drawEvent(n, selection.channel, true);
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
      const ids = new Set(box);
      // Keep the dragged note above all overlapping notes before and after the acknowledgement.
      const foreground = ghost ?? (selection?.channel === -1 ? notes[selection.id] : undefined);
      for (const n of notes) if (n.id !== foreground?.id) drawNote(n, ids.has(n.id));
      if (foreground) drawNote(foreground, true);
      if (rect) {
        const [a, b, c, d] = rect;
        fill(a, b, c - a, d - b, '#79bbdf24');
        g.strokeStyle = fg;
        g.strokeRect(a, b, c - a, d - b);
      }
      g.restore();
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
      additive: additive || e.shiftKey,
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
        g.mode =
          tool === 'Erase'
            ? 'erase'
            : g.note && g.additive
              ? 'toggle'
              : resize && b <= top + edge
                ? 'end'
                : resize && b >= bottom - edge
                  ? 'start'
                  : 'move';
        ghostChannel = ch;
        if (g.mode !== 'toggle') select({ id: hit.id, channel: ch });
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
    if (g.mode === 'scroll') {
      g.axis ??= !events && g.ox > left && Math.abs(dx) > Math.abs(dy) ? 'x' : 'y';
      if (g.axis === 'x') {
        if (!lock) pan(g.camera - (dx / span) * 1350);
      } else seek(g.origin + dy / step);
    } else if (g.mode === 'box') rect = [g.ox, g.oy, g.px, g.py];
    else if (g.mode === 'erase' || g.mode === 'toggle') return;
    else if (g.mode === 'add') {
      const kind = kinds.indexOf(tool) + 1;
      const target = shot(g.py);
      ghost = {
        id: -1,
        kind,
        x: column(g.px),
        beat: kind === 2 ? Math.min(g.at, target) : target,
        above: 1,
        end: kind === 2 ? (g.at === target ? g.at + 1 / grid : Math.max(g.at, target)) : target,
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
            : clip(Math.round(n.x + (dx / span) * 1350), camera - 675, camera + 675),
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
    const ids = new Set(g.additive ? box : []);
    if (g.additive && selection?.channel === -1) ids.add(selection.id);
    if (g.mode === 'toggle' && g.note && !g.moved) {
      if (!ids.delete(g.note.id)) ids.add(g.note.id);
      group([...ids]);
    } else if (g.mode === 'scroll') {
      if (!g.moved) {
        select(null);
        seek(g.at);
      }
    } else if (g.mode === 'add') {
      commit({
        op: 'add',
        kind: kinds.indexOf(tool) + 1,
        x: n?.x ?? column(g.ox),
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
      const matches = notes
        .filter(
          (n) =>
            X(n.x) >= Math.min(g.ox, g.px) &&
            X(n.x) <= Math.max(g.ox, g.px) &&
            Y(n.end) <= Math.max(g.oy, g.py) &&
            Y(n.beat) >= Math.min(g.oy, g.py)
        )
        .map((n) => n.id);
      group(g.additive ? [...new Set([...ids, ...matches])] : matches);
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
