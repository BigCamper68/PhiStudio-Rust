<script lang="ts">
 import {onMount} from 'svelte';
 import {colors,type Note} from './model';
 let {notes,beat,selected,grid,zoom,light,busy,select,seek,edit,pause}:{
   notes:Note[];beat:number;selected:number|null;grid:number;zoom:number;light:boolean;busy:boolean;
   select:(id:number|null)=>void;seek:(beat:number)=>void;edit:(id:number,patch:Partial<Note>)=>void;pause:()=>void;
 }=$props();
 let canvas:HTMLCanvasElement;
 let width=$state(0),height=$state(0);
 let gesture:{id:number;x:number;y:number;at:number;note?:Note;dragged:boolean}|undefined;
 let ghost=$state<Note|null>(null);
 const ruler=22;
 let step=$derived(width/zoom);
 let head=$derived(width*.32);
 let limit=$derived(Math.max(1,height-ruler-20));
 function pxX(b:number) { return head+(b-beat)*step; }
 function pxY(x:number) { return ruler+10+limit*(.5-Math.min(675,Math.max(-675,x))/1350); }
 const clamp=(n:number,min:number,max:number)=>Math.max(min,Math.min(max,n));

 function paint() {
   if(!width||!height||!canvas) return;
   const ctx=canvas.getContext('2d')!;
   const ratio=devicePixelRatio;
   ctx.setTransform(ratio,0,0,ratio,0,0);
   ctx.clearRect(0,0,width,height);
   const main=light?'#304158':'#e9f0f9';
   const faint=light?'#52657c':'#91a1b6';
   const border=light?'#d6dfeb':'#253249';
   const accent=light?'#007965':'#73edca';
   ctx.fillStyle=light?'#e4ecf4':'#141b2a';
   ctx.fillRect(0,0,width,ruler);
   ctx.font='11px system-ui';
   for(let i=0;i<5;i++){
     ctx.fillStyle=border;
     ctx.fillRect(0,Math.floor(pxY((i-2)*337.5)),width,1);
   }
   const first=Math.max(0,Math.floor(beat-zoom*.32));
   for(let b=first;b<=beat+zoom*.68;b++){
     const x=Math.floor(pxX(b));
     ctx.fillStyle=b%4===0?(light?'#aabacd':'#455777'):border;
     ctx.fillRect(x,0,1,height);
     if(step/grid>=7) {
       ctx.globalAlpha=.5;
       for(let j=1;j<grid;j++) ctx.fillRect(Math.floor(x+j*step/grid),ruler,1,height);
       ctx.globalAlpha=1;
     }
     if(step>36||b%2===0) {
       ctx.fillStyle=b%4===0?main:faint;
       ctx.fillText(String(b),x+6,15);
     }
   }
   function noteShape(n:Note){
     const x=pxX(n.beat), y=pxY(n.x), end=pxX(n.end);
     if(x>width+16||end< -16)return;
     const color=colors[n.kind-1];
     if(n.kind===2){
       ctx.fillStyle=color+'60';
       ctx.fillRect(x,y-5,end-x,10);
       ctx.fillStyle=color;
       ctx.fillRect(end-2,y-6,4,12);
     }
     const active=n.id===selected;
     if(active) {
       ctx.strokeStyle=main; ctx.lineWidth=1.6;
       ctx.beginPath();ctx.roundRect(x-13,y-10,26,20,5);ctx.stroke();
     }
     ctx.fillStyle=color;
     ctx.beginPath();ctx.roundRect(x-9,y-6,18,12,3);ctx.fill();
     ctx.fillStyle='#132436';
     if(n.kind===3){
       ctx.strokeStyle='#132436';ctx.lineWidth=1.6;
       ctx.beginPath();ctx.moveTo(x-4,y+2);ctx.lineTo(x,y-2);ctx.lineTo(x+4,y+2);ctx.stroke();
     } else ctx.fillRect(x-5,y-1,10,2);
   }
   for(const n of notes) if(n.id!==selected)noteShape(n);
   const focus=ghost??(selected===null?null:notes[selected]);
   if(focus)noteShape(focus);
   ctx.fillStyle=accent;
   ctx.fillRect(Math.round(head)-1,0,2,height);
   ctx.beginPath();ctx.moveTo(head-6,0);ctx.lineTo(head+6,0);ctx.lineTo(head,9);ctx.fill();
 }
 onMount(()=>{
   const resize=new ResizeObserver(()=>{
     width=canvas.clientWidth; height=canvas.clientHeight;
     canvas.width=Math.round(width*devicePixelRatio);canvas.height=Math.round(height*devicePixelRatio);
     paint();
   });
   resize.observe(canvas);
   return ()=>resize.disconnect();
 });
 $effect(paint);

 function down(e:PointerEvent){
   if(busy||gesture||e.button!==0||!e.isPrimary)return;
   pause();
   const x=e.offsetX,y=e.offsetY;
   let note:Note|undefined, distance=18;
   if(y>=ruler)for(const n of notes){
     const d=Math.hypot(x-clamp(x,pxX(n.beat),pxX(n.end)),y-pxY(n.x));
     if(d<distance){note=n;distance=d;}
   }
   if(note)select(note.id);
   gesture={id:e.pointerId,x,y,at:beat,note,dragged:false};
   canvas.setPointerCapture(e.pointerId);
 }
 function move(e:PointerEvent){
   const g=gesture;
   if(!g||g.id!==e.pointerId)return;
   const dx=e.offsetX-g.x,dy=e.offsetY-g.y;
   if(!g.dragged && Math.hypot(dx,dy)<5)return;
   g.dragged=true;
   if(g.note){
     const n=g.note;
     const at=Math.abs(dx)<4?n.beat:Math.max(0,Math.round((n.beat+dx/step)*grid)/grid);
     const x=Math.abs(dy)<4?n.x:clamp(Math.round(n.x-dy*1350/limit),-675,675);
     ghost={...n,beat:at,end:at+(n.end-n.beat),x};
   } else seek(g.at-dx/step);
 }
 function release(e:PointerEvent){
   const g=gesture;
   if(!g||g.id!==e.pointerId)return;
   gesture=undefined;
   if(e.type==='pointerup'){
     if(g.note&&ghost){
       const patch:Partial<Note>={};
       if(g.note.x!==ghost.x)patch.x=ghost.x;
       if(g.note.beat!==ghost.beat)patch.beat=ghost.beat;
       if(Object.keys(patch).length)edit(g.note.id,patch);
     } else if(!g.note&&!g.dragged){
       select(null);
       seek(Math.round((g.at+(g.x-head)/step)*grid)/grid);
     }
   }else if(!g.note)seek(g.at);
   ghost=null;
 }
</script>

<canvas aria-label="Note timeline" bind:this={canvas} onpointerdown={down} onpointermove={move}
 onpointerup={release} onpointercancel={release} onlostpointercapture={release}></canvas>
