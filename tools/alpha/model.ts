export type Note = { id:number; beat:number; end:number; x:number; above:number; kind:number };
export type State = {
  title:string; lines:{name?:string; notes:Note[]}[];
  tempo:[number,number,number][]; revision:number; undo:boolean; redo:boolean;
  dirty:boolean; library:string[]; selected:number|null;
};
export type Action = {op:string; [key:string]:unknown};
export const kinds = ['Tap','Hold','Flick','Drag'];
export const colors = ['#67ccff','#73edca','#ff84a5','#f4dd8b'];

declare global {
  interface Window {
    Phi: {
      post:(json:string)=>void;
      move:(ms:number,playing:boolean)=>void;
      viewport:(x:number,y:number,w:number,h:number)=>void;
      close:()=>void;
    };
    receive:(json:string)=>void;
    clockTick:(ms:number)=>void;
    suspendPlayback:()=>void;
    back:()=>void;
  }
}

// Rust supplies the tempo breakpoints, including chart seconds at each key.
export function segment(state:State, value:number, axis:0|1) {
  let lo=0, hi=state.tempo.length;
  while (lo+1<hi) {
    const mid=(lo+hi)>>1;
    if(state.tempo[mid][axis]<=value) lo=mid;
    else hi=mid;
  }
  return state.tempo[lo];
}
export function seconds(state:State, beat:number) {
  const [b,s,bpm]=segment(state,beat,0);
  return s+(beat-b)*60/bpm;
}
export function position(state:State, sec:number) {
  const [b,s,bpm]=segment(state,sec,1);
  return b+(sec-s)*bpm/60;
}
export function endBeat(state:State) {
  let end=16;
  for (const line of state.lines) for (const n of line.notes) end=Math.max(end,n.end+4);
  return Math.ceil(end);
}
export function timecode(s:number) {
  const ms=Math.max(0,Math.round(s*1000));
  return String(Math.floor(ms/60000)).padStart(2,'0')+':'+
    String(Math.floor(ms/1000)%60).padStart(2,'0')+'.'+String(ms%1000).padStart(3,'0');
}
