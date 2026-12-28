export type Note = {
  begin: string;
  finish: string;
  fake: boolean;
  alpha: number;
  size: number;
  speed: number;
  visible: number;
  offset: number;
  area: number | null;
  tint: number[] | null;
  id: number;
  beat: number;
  end: number;
  x: number;
  above: number;
  kind: number;
};
export type LineProperties = {
  Name: string;
  Texture: string;
  anchor: [number, number];
  Group: number;
  bpmfactor: number;
  father: number;
  rotateWithFather: boolean;
  isCover: number;
  zOrder: number;
  attachUI: string | null;
};
export type MediaReport = { generation: number; duration: number; peaks: number[]; warning: string | null };
export type Picker = {
  key: string;
  suggested: number | null;
  choices: { name: string; notes: number; events: number; source: string; format: string }[];
};
export type MediaInput = { name: string; details: string } | null;
export type State = {
  inputs: { audio: MediaInput; image: MediaInput };
  restored: { beat: number; line: number } | null;
  checkpointWarning: string | null;
  generation: number;
  packages: { key: string; name: string; notes: number; events: number | null }[];
  media: { music: string | null; image: string | null; offset: number };
  origin: { key: string; index: number } | null;
  focus: number | null;
  chart: {
    groups: string[] | null;
    keys: { index: number; beat: number; bpm: number }[];
    undo: string | null;
    history: [string, boolean][];
    cursor: number;
    metadata: {
      name: string;
      level: string;
      composer: string;
      charter: string;
      illustrator: string | null;
      offset_ms: number;
      background_dim: number | null;
      aspect_ratio: number | null;
      force_aspect_ratio: boolean;
    };
  };
  title: string;
  clipboard: { notes: number; events: number; first: number; last: number }[];
  group: (Group & { line: number | null; layer: number | null }) | null;
  lines: { name?: string; properties: LineProperties | null; notes: Note[]; layers: Interval[][][] }[];
  tempo: [number, number, number][];
  revision: number;
  undo: boolean;
  redo: boolean;
  dirty: boolean;
  library: string[];
  selected: number | null;
  event: [number, number] | null;
};
export type Action = { op: string; [key: string]: unknown };
export const kinds = ['Tap', 'Hold', 'Flick', 'Drag'];

declare global {
  interface Window {
    noteSkin: string[];
    Phi: {
      post: (json: string) => void;
      configure: (raw: string) => void;
      volume: (music: number, hits: number) => void;
      move: (ms: number, playing: boolean, rate: number) => void;
      viewport: (x: number, y: number, w: number, h: number) => void;
      close: () => void;
    };
    receive: (json: string) => void;
    preferenceError: () => void;
    mediaReady: (raw: string) => void;
    clockTick: (ms: number) => void;
    suspendPlayback: () => void;
    back: () => void;
  }
}

// Rust supplies the tempo breakpoints, including chart seconds at each key.
export function segment(state: State, value: number, axis: 0 | 1) {
  let lo = 0,
    hi = state.tempo.length;
  while (lo + 1 < hi) {
    const mid = (lo + hi) >> 1;
    if (state.tempo[mid][axis] <= value) lo = mid;
    else hi = mid;
  }
  return state.tempo[lo];
}
export function seconds(state: State, beat: number) {
  const [b, s, bpm] = segment(state, beat, 0);
  return s + ((beat - b) * 60) / bpm;
}
export function position(state: State, sec: number) {
  const [b, s, bpm] = segment(state, sec, 1);
  return b + ((sec - s) * bpm) / 60;
}
export function endBeat(state: State) {
  let end = Math.max(16, (state.tempo.at(-1)?.[0] ?? 0) + 4);
  for (const line of state.lines) for (const n of line.notes) end = Math.max(end, n.end + 4);
  for (const line of state.lines)
    for (const layer of line.layers)
      for (const track of layer) for (const ev of track) end = Math.max(end, ev.until + 4);
  return Math.ceil(end);
}
export function timecode(s: number) {
  const ms = Math.max(0, Math.round(s * 1000));
  return (
    String(Math.floor(ms / 60000)).padStart(2, '0') +
    ':' +
    String(Math.floor(ms / 1000) % 60).padStart(2, '0') +
    '.' +
    String(ms % 1000).padStart(3, '0')
  );
}

export type Interval = {
  begin: string;
  finish: string;
  left: number;
  right: number;
  linkGroup: number;
  bezier: number[] | null;
  id: number;
  beat: number;
  until: number;
  start: number;
  end: number;
  linked: boolean;
  easing: number;
  custom: boolean;
  samples: number[];
  values: number[] | null;
};
export const channels = ['Move X', 'Move Y', 'Rotate', 'Alpha', 'Speed'];
export const hues = ['#8fcbe7', '#8faad9', '#cf889e', '#c6ab77', '#bfc4c9'];
export const easings = [
  'Static',
  'Linear',
  'Out Sine',
  'In Sine',
  'Out Quad',
  'In Quad',
  'InOut Sine',
  'InOut Quad',
  'Out Cubic',
  'In Cubic',
  'Out Quart',
  'In Quart',
  'InOut Cubic',
  'InOut Quart',
  'Out Quint',
  'In Quint',
  'Out Expo',
  'In Expo',
  'Out Circ',
  'In Circ',
  'Out Back',
  'In Back',
  'InOut Circ',
  'InOut Back',
  'Out Elastic',
  'In Elastic',
  'Out Bounce',
  'In Bounce',
  'InOut Bounce',
  'InOut Elastic',
];
export const fmt = (n: number) => String(Number(n.toFixed(4)));
export type Selection = { channel: number; id: number } | null;

export type Group = { notes: number[]; events: [number, number][] };
export type ToolCommand = { name: string; [key: string]: unknown };
export const emptyGroup = (): Group => ({ notes: [], events: [] });
export function describe(group: Group) {
  const n = group.notes.length,
    e = group.events.length;
  return [n ? n + (n === 1 ? ' note' : ' notes') : '', e ? e + (e === 1 ? ' event' : ' events') : '']
    .filter(Boolean)
    .join(' · ');
}
export function eventSet(group: Group) {
  const result = channels.map(() => new Set<number>());
  for (const [ch, id] of group.events) result[ch].add(id);
  return result;
}

type Delta = {
  base: number;
  line?: number;
  layers?: Interval[][][];
  remove?: number | null;
  note?: Note | null;
};

// A document generation always starts from a full snapshot. Adjacent Rust
// history steps can instead replace one note or one line's event tracks.
export function updateLines(previous: State | undefined, delta: Delta) {
  if (!previous || previous.revision !== delta.base) return;
  if (delta.line === undefined) return previous.lines;
  const lines = previous.lines.slice();
  const original = lines[delta.line];
  if (!original) return;
  const row = (lines[delta.line] = { ...original });
  if (delta.layers) row.layers = delta.layers;
  else {
    const notes = (row.notes = original.notes.slice());
    let from = notes.length;
    if (delta.remove != null) {
      if (!notes[delta.remove]) return;
      notes.splice(delta.remove, 1);
      from = delta.remove;
    }
    if (delta.note) {
      if (delta.note.id > notes.length) return;
      notes.splice(delta.note.id, 0, delta.note);
      from = Math.min(from, delta.note.id);
    }
    const end = delta.note && delta.remove != null ? Math.max(delta.remove, delta.note.id) + 1 : notes.length;
    for (let i = from; i < end; i++) if (notes[i].id !== i) notes[i] = { ...notes[i], id: i };
  }
  return lines;
}

export type Controls = {
  width: number;
  minor: boolean;
  labels: boolean;
  scale: number;
  hud: boolean;
  style: 'phira' | 'phigros';
  combo: 'autoplay' | 'combo' | 'record';
  particles: boolean;
  accuracy: boolean;
  doubleHint: boolean;
  highlight: boolean;
  mark: boolean;
  shaders: boolean;
  delays: number[];
  note: {
    above: number;
    is_fake: number;
    alpha: number;
    size: number;
    speed: number;
    visible_time: number;
    y_offset: number;
  };
  line: { x: number; y: number; rotation: number; alpha: number; speed: number };
};
