import {useEffect,useState,useRef} from 'react'
import {listen} from '@tauri-apps/api/event'
import {invoke} from '@tauri-apps/api/core'
import {Copy,Keyboard,Pause} from 'lucide-react'

export function Capture(){
 const [phase,setPhase]=useState('Starting shortcut…')
 const preview=useRef<HTMLTextAreaElement>(null)
 const [armed,setArmed]=useState(true)
 useEffect(()=>{
 const listeners=[listen<string>('complete',e=>setPhase(e.payload)),listen<string>('preview',e=>{if(preview.current)preview.current.value=e.payload}),listen('ready',()=>setPhase('Ready · Hold Ctrl + Win')),listen<string>('phase',e=>setPhase(e.payload)),listen<string>('stopped',e=>{setArmed(false);setPhase(e.payload||'Shortcut paused')})]
 void Promise.all(listeners).then(()=>invoke('arm',{enabled:true})).catch(e=>{setArmed(false);setPhase(String(e))})
 return ()=>{for(const l of listeners)void l.then(stop=>stop())}
 },[])
 async function toggle(){
 setPhase(armed?'Stopping…':'Starting…')
 setArmed(true)
 try{await invoke('arm',{enabled:!armed})}catch(e){setPhase(String(e));setArmed(false)}
 }
 return <div className="mt-6">
 <textarea id="transcript" className="w-full resize-none mb-5 rounded-2xl bg-white/5 border border-white/10 p-5 text-lg leading-relaxed focus:outline-teal-200/60" rows={4} aria-label="Latest dictation" placeholder="Your words will appear here…" ref={preview}/><div className="flex items-center gap-5"><button onClick={toggle} className="flex shrink-0 cursor-pointer items-center gap-2 bg-teal-200 hover:bg-teal-100 text-zinc-950 font-medium rounded-xl px-5 py-3">{armed?<Pause size={15}/>:<Keyboard size={16}/>}{armed?'Pause shortcut':'Enable shortcut'}</button><button title="Copy latest text" aria-label="Copy latest text" onClick={()=>{const text=preview.current?.value;if(text)void navigator.clipboard.writeText(text).then(()=>setPhase("Copied")).catch(()=>setPhase("Select the text and press Ctrl + C"))}}><Copy size={16}/></button><span role="status">{phase}</span></div>
 <p className="mt-5 text-sm text-zinc-400">Click a text field, hold Ctrl + Win, and speak when the blue waveform appears. Release either key to stop recording. Let go of both keys to type.</p></div>
}
export function Hud(){
 const [phase,setPhase]=useState('Listening')
 const waveform=useRef<HTMLCanvasElement>(null)
 useEffect(()=>{
 let rms=0,frame=0
 const wake=()=>{if(!frame)frame=requestAnimationFrame(draw)}
 const levels:number[]=Array(5).fill(0)
 const l=listen<number>('level',e=>{rms=Math.min(1,Math.sqrt(e.payload*6));wake()})
 const fault=listen<string>('fault',e=>setPhase('!'+e.payload))
 const p=listen<string>('phase',e=>{levels.fill(0);rms=0;setPhase(e.payload);wake()})
 const ctx=waveform.current!.getContext('2d')!
 function draw(){
 levels.shift();levels.push(rms);rms*=.88
 ctx.clearRect(0,0,40,20);ctx.fillStyle='#acccff'
 levels.forEach((v,i)=>{const h=[4,8,12,8,4][i]!+v*8;ctx.beginPath();ctx.roundRect(2+i*8,10-h/2,4,h,2);ctx.fill()})
 // Stop once the bars are flat. A hidden window must not redraw 60 times a second.
 frame=rms>.01||levels.some(v=>v>.01)?requestAnimationFrame(draw):0
 }
 wake()
 return ()=>{cancelAnimationFrame(frame);void fault.then(f=>f());void l.then(f=>f());void p.then(f=>f())}
 },[])
 const error=phase.startsWith('!')
 return <div className={error?'pill fault':'pill '+phase}>
 <canvas hidden={error} ref={waveform} width="40" height="20" className="w-[16px] h-[8px]"/>
 {error&&phase.slice(1)}</div>
}

