<script lang="ts">
 import {onMount} from 'svelte';
 import Icon from './Icon.svelte';
 import Timeline from './Timeline.svelte';
 import {colors,kinds,seconds,position,timecode,segment,endBeat,type State,type Action,type Note} from './model';
 let doc=$state.raw<State>();
 let line=$state(0), selected=$state<number|null>(null), grid=$state(4), zoom=$state(8);
 let expanded=$state(false);
 let light=$state(false),playing=$state(false),sec=$state(0),lastSync=0;
 let modal=$state(false),pending=$state<Action|null>(null),discard=$state<Action|null>(null);
 let toast=$state(''),previewError=$state(false),title=$state('Untitled'),bpm=$state(150);
 let viewport=$state<HTMLElement>();
 let last=0, timer=0, waitingUntil=0;
 let notes=$derived(doc?.lines[line]?.notes??[]);
 let pick=$derived(selected===null?undefined:notes[selected]);
 let beat=$derived(doc?position(doc,sec):0);
 let limit=$derived(doc?endBeat(doc):16);
 let length=$derived(doc?seconds(doc,limit):10);
 let tempo=$derived(doc?segment(doc,beat,0)[2]:150);
 let busy=$derived(!!pending);
 let addKind=$state(1);
 const opens=['blank','demo','dense','import','open'];
 function notify(message:string){
   toast=message; clearTimeout(timer);
   timer=window.setTimeout(()=>toast='',3600);
 }
 function move(time:number,play=false){
   sec=Math.max(0,Math.min(length,time));
   last=sec;lastSync=performance.now();waitingUntil=lastSync+60;
   playing=play;window.Phi.move(Math.round(sec*1000),playing);
 }
 function pause(){if(playing)move(sec);}
 function seek(b:number){if(doc)move(seconds(doc,Math.max(0,b)));}
 function play(){move(sec>=length-.001?0:sec,!playing);}
 function select(id:number|null){selected=id;if(id!==null)addKind=notes[id].kind;}
 function send(action:Action,force=false){
   if(busy)return;
   pause();
   if(!force && doc?.dirty && (opens.includes(action.op)||action.op==='close')){
     discard=action;return;
   }
   discard=null;
   if(action.op==='close'){window.Phi.close();return;}
   pending=action;
   window.Phi.post(JSON.stringify({...action,revision:doc?.revision??0}));
 }
 function edit(id:number,patch:Partial<Note> & {length?:number}){
   send({op:'edit',line,index:id,grid,...patch});
 }
 function receive(raw:string){
   const action=pending;
   pending=null;
   const data=JSON.parse(raw);
   if(data.error){
     notify(data.error);
     if(!doc)clearTimeout(timer);
     return;
   }
   if(!action)return;
   doc=data as State;
   if(opens.includes(action.op)||action.op==='state'){
     line=0;selected=doc.lines[0].notes.length?0:null;
     addKind=doc.lines[0].notes[0]?.kind??1;
     modal=false;
     move(action.op==='demo'||(action.op==='state'&&doc.title==='PhiStudio demo') ? 0.3 : 0);
   } else if(action.op==='save'||action.op==='export'){
      notify(action.op==='save'?'Copy saved in Projects':'RPE JSON exported to Downloads');
   } else {
      select(doc.selected);
      if(action.op==='add'||action.op==='edit'){
        const n=doc.selected===null?undefined:doc.lines[line].notes[doc.selected];
        if(n&&(n.beat<beat-.3*zoom||n.beat>beat+.65*zoom))seek(n.beat);
        else move(sec);
      }else move(sec);
   }
 }
 function back(){
   if(discard)discard=null;
   else if(modal)modal=false;
   else if(expanded)expanded=false;
   else send({op:'close'});
 }
 function shortcuts(e:KeyboardEvent){
   if(e.target instanceof HTMLInputElement||e.target instanceof HTMLSelectElement)return;
   if(e.key==='Escape'){back();return;}
   if(modal||discard||busy||!doc)return;
   if(e.code==='Space'){e.preventDefault();play();}
   if(expanded)return;
   if(e.key==='Delete'&&pick)send({op:'delete',line,index:pick.id});
   if(e.ctrlKey||e.metaKey){
     const op=e.key==='s'?'save':e.key==='z'?(e.shiftKey?'redo':'undo'):null;
     if(op){e.preventDefault();send({op});}
   }
 }
 function bounds(){
   if(!viewport)return;
   const b=viewport.getBoundingClientRect();
   window.Phi.viewport(b.x/innerWidth,b.y/innerHeight,b.width/innerWidth,b.height/innerHeight);
 }
 $effect(()=>{
   if(!viewport)return;
   const ro=new ResizeObserver(bounds);
   ro.observe(viewport);
   return ()=>ro.disconnect();
 });
 onMount(()=>{
   window.receive=receive;
   window.back=back;
   window.suspendPlayback=()=>{playing=false;};
   window.clockTick=(ms)=>{
     previewError=ms===-2;
     if(previewError)playing=false;
     if(ms<0||!playing||performance.now()<waitingUntil)return;
     last=ms/1000;lastSync=performance.now();
   };
   let frame:number;
   function animate(now:number){
     if(playing){
       sec=last+Math.min(.15,Math.max(0,(now-lastSync)/1000));
       if(sec>=length)move(length);
     }
     frame=requestAnimationFrame(animate);
   }
   send({op:'state'});
   frame=requestAnimationFrame(animate);
   return ()=>cancelAnimationFrame(frame);
 });
</script>

<svelte:window onkeydown={shortcuts} onresize={bounds}/>
<main class={{light,expanded}}>
{#if doc}
<header inert={!!(modal||discard)}>
 <button class="brand" aria-label="Projects" onclick={()=>{pause();modal=true}}>
  <svg width="26" height="26" viewBox="0 0 32 32" aria-hidden="true"><rect width="32" height="32" rx="9" fill="var(--a)"/><path d="M17 5 14 27 M12 9C3 13 7 24 16 22S30 8 17 10" fill="none" stroke="var(--ink)" stroke-width="3" stroke-linecap="round"/></svg>
  <span>PhiStudio</span>
 </button>
 <i></i>
 <button class="project" onclick={()=>{pause();modal=true}}><Icon name="folder"/><b>{doc.title||'Untitled'}</b>{#if doc.dirty}<em title="Unsaved edits"></em>{/if}</button>
 <div class="grow"></div>
 <button aria-label="Undo" disabled={!doc.undo||busy} onclick={()=>send({op:'undo'})}><Icon name="undo"/></button>
 <button aria-label="Redo" disabled={!doc.redo||busy} onclick={()=>send({op:'redo'})}><Icon name="redo"/></button>
 <i></i>
 <button aria-label="Switch theme" onclick={()=>light=!light}><Icon name="theme"/></button>
 <button aria-label="Export JSON" disabled={busy} onclick={()=>send({op:'export'})}><Icon name="export"/><span class="wide">Export</span></button>
 <button class="primary" disabled={busy} onclick={()=>send({op:'save'})}><Icon name="save"/> Save copy</button>
</header>
<section class="workspace" inert={!!(modal||discard)}>
 <div class="stage">
  <div class="viewport" bind:this={viewport}>
   <button class="expand" aria-label={expanded?'Restore editor':'Expand preview'} onclick={()=>expanded=!expanded}>
    <Icon name={expanded?'restore':'expand'}/>
   </button>
   {#if previewError}<span class="error">Preview unavailable for this chart</span>{/if}
  </div>
  <div class="transport">
   <time>{timecode(sec)}</time>
   <div class="grow"></div>
   <button aria-label="Return to start" onclick={()=>move(0)}><Icon name="start"/></button>
   <button aria-label="Previous step" onclick={()=>seek(beat-1/grid)}><Icon name="left"/></button>
   <button class="primary play" disabled={previewError} aria-label={playing?'Pause':'Play'} onclick={play}><Icon name={playing?'pause':'play'}/></button>
   <button aria-label="Next step" onclick={()=>seek(beat+1/grid)}><Icon name="right"/></button>
   <div class="grow"></div>
   <small>{Number(tempo.toFixed(2))} BPM</small>
  </div>
 </div>
 <aside>
  <div class="row heading"><strong>{pick?'Note inspector':'Placement'}</strong>
   <div class="grow"></div>{#if pick}<button class="compact" aria-label="Deselect" onclick={()=>select(null)}><Icon name="close"/></button>{/if}
  </div>
  <div class="details">
   <div class="types">
    {#each kinds as name,i}
     <button class={{chosen:(pick?.kind??addKind)===i+1}} style:--kind={colors[i]}
       onclick={()=>{if(pick)edit(pick.id,{kind:i+1});else addKind=i+1;}}>{name}</button>
    {/each}
   </div>
   {#if pick}
    {const n=$derived(pick)}
    {#snippet adjust(label:string,value:number,delta:number,apply:(v:number)=>void)}
    <div class="row control"><span>{label}</span>
     <button aria-label={'Decrease '+label} onclick={()=>apply(value-delta)}><Icon name="minus"/></button>
     <b>{Number(value.toFixed(3))}</b>
     <button aria-label={'Increase '+label} onclick={()=>apply(value+delta)}><Icon name="add"/></button>
    </div>
    {/snippet}
    {@render adjust('Beat',n.beat,1/grid,v=>edit(n.id,{beat:Math.max(0,v)}))}
    {@render adjust('X',n.x,25,v=>edit(n.id,{x:v}))}
    {#if n.kind===2}{@render adjust('Length',n.end-n.beat,1/grid,v=>edit(n.id,{length:Math.max(1/grid,v)}))}{/if}
    <div class="row pair">
     <button onclick={()=>edit(n.id,{above:n.above===1?2:1})}>{n.above===1?'Above':'Below'}</button>
     <button class="danger" onclick={()=>send({op:'delete',index:n.id,line})}><Icon name="trash"/>Delete</button>
    </div>
   {:else}
    <p>Choose a note type and add it at the playhead. Drag a note to change its beat and X position.</p>
   {/if}
  </div>
 </aside>
</section>
<section class="track" inert={!!(modal||discard)}>
 <div class="strip">
  <select disabled={busy} aria-label="Judge line" value={line} onchange={e=>{pause();line=Number(e.currentTarget.value);selected=null;}}>
    {#each doc.lines as item,i}<option value={i}>{i+1} · {item.name||'Line '+(i+1)}</option>{/each}
  </select>
  <small>{notes.length} notes</small>
  <div class="grow"></div>
  <span class="wide">Beat {beat.toFixed(2)}</span>
  <label><Icon name="grid"/><select aria-label="Snap" bind:value={grid}>{#each [1,2,3,4,6,8,12,16,24,32] as d}<option value={d}>1/{d}</option>{/each}</select></label>
  <button aria-label="Zoom out" disabled={zoom>=32} onclick={()=>zoom*=2}><Icon name="minus"/></button>
  <Icon name="zoom"/>
  <button aria-label="Zoom in" disabled={zoom<=2} onclick={()=>zoom/=2}><Icon name="add"/></button>
  <button class="add" disabled={busy} onclick={()=>send({op:'add',line,beat,grid,x:0,kind:pick?.kind??addKind})}><Icon name="add"/>Add {kinds[(pick?.kind??addKind)-1]}</button>
 </div>
 <Timeline {notes} {beat} {selected} {grid} {zoom} {light} {busy} {select} {seek} {edit} {pause}/>
</section>
{#if modal}
 <div class="cover" inert={!!discard}>
  <article>
   <div class="row"><h2>Projects</h2><div class="grow"></div><button aria-label="Close projects" onclick={()=>modal=false}><Icon name="close"/></button></div>
   <div class="row new">
    <input aria-label="Chart title" maxlength="48" bind:value={title}/>
    <input aria-label="BPM" type="number" min="1" max="1000" bind:value={bpm}/> BPM
    <button class="primary" disabled={busy} onclick={()=>send({op:'blank',title,bpm})}>Create</button>
   </div>
   <div class="row">
    <button class="add" onclick={()=>send({op:'import'})}>Import RPE JSON</button>
    <button onclick={()=>send({op:'demo'})}>Demo</button>
    <button onclick={()=>send({op:'dense'})}>2,400 notes</button>
   </div>
   <p>Alpha · Chart JSON only. Music and custom assets stay outside this preview.</p>
   <h3>Saved on this device</h3>
   {#each doc.library as key}
     <button class="entry" onclick={()=>send({op:'open',key})}><Icon name="folder"/>
       <b>{key.slice(key.indexOf('-',6)+1,-5)}</b><div class="grow"></div>
       <small>{new Date(Number(key.split('-')[1])).toLocaleString()}</small>
     </button>
   {:else}<p>Use Save copy to keep a project here.</p>{/each}
  </article>
 </div>
{/if}
{#if discard}
 <div class="cover"><article>
  <h2>Discard unsaved edits?</h2>
  <p>Cancel and use Save copy to keep your changes.</p>
  <div class="row pair"><button onclick={()=>discard=null}>Cancel</button><button class="danger" onclick={()=>discard&&send(discard,true)}>Discard</button></div>
 </article></div>
{/if}
{:else}<div class="loading">Opening PhiStudio…</div>{/if}
{#if toast||busy}<div class="toast">{busy?'Working…':toast}</div>{/if}
</main>
