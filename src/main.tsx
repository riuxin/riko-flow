import {createRoot} from 'react-dom/client'
import {useState,useEffect} from 'react'
import {invoke} from '@tauri-apps/api/core'
import {listen} from '@tauri-apps/api/event'
import {AudioLines,History,ShieldCheck,BookOpen,Headphones,Cpu,Keyboard,Trash2,Copy,Download} from 'lucide-react'
import './style.css'
import {Capture,Hud} from './Capture'
const hud=location.hash==='#hud'
if(hud)document.body.className='overlay'
type Pair=[string,string]
type Entry={id:number,text:string,stamp:string,ms:number,app:string,engine:string}
const nav=['Dictation','History','App rules','Vocabulary','Meetings','Engines','Hotkeys & audio']
const icons=[AudioLines,History,ShieldCheck,BookOpen,Headphones,Cpu,Keyboard]
function list<T>(group:string,query=''){return invoke<T[]>('list',{group,query})}
function save(group:string,key:string,value:string|null){return invoke('save',{group,key,value})}
function alertError(e:unknown){window.alert(String(e))}
function copy(text:string){navigator.clipboard.writeText(text).catch(alertError)}
function exportMd(body:string){invoke('export_notes',{body}).then(p=>window.alert('Saved to '+String(p))).catch(alertError)}
function Collection({group,title,hint,options}:{group:string,title:string,hint:string,options?:string[]}){
 const [rows,set]=useState<Pair[]>([])
 const [key,k]=useState(''),[val,v]=useState(options?.[0]??'')
 const refresh=()=>list<Pair>(group).then(set).catch(alertError)
 useEffect(()=>{void refresh()},[group])
 return <article><h2>{title}</h2><p>{hint}</p><form onSubmit={e=>{e.preventDefault();save(group,key,val).then(()=>{k('');v(options?.[0]??'');void refresh()}).catch(alertError)}}>
 <input required placeholder={group==='dictionary'?'Term':'Match'} value={key} onChange={e=>k(e.target.value)}/>
 {options?<select value={val} onChange={e=>v(e.target.value)}>{options.map(o=><option key={o}>{o}</option>)}</select>:group!=='dictionary'&&<textarea required rows={1} placeholder="Replacement" value={val} onChange={e=>v(e.target.value)}/>}
 <button className="primary">Save</button></form>
 {rows.map(([a,b])=><div key={a} className="row"><button className="grow text-left" onClick={()=>{k(a);v(b)}}>{a}</button><span className="truncate max-w-56">{b}</span><button aria-label={'Remove '+a} onClick={()=>save(group,a,null).then(refresh).catch(alertError)}><Trash2 size={15}/></button></div>)}</article>
}
function Archive({group}:{group:string}){
 const [q,query]=useState(''),[items,set]=useState<Entry[]>([])
 useEffect(()=>{let live=true;list<Entry>(group,q).then(x=>{if(live)set(x)}).catch(alertError);return()=>{live=false}},[group,q])
 return <><input className="w-full" placeholder="Search saved text" value={q} onChange={e=>query(e.target.value)}/>
 {!items.length&&<article><h2>No matching entries</h2><p>Enable local history in App rules to save future sessions.</p></article>}
 {items.map(r=><article key={r.id}><small>{r.stamp} · {r.app} · {r.engine} {r.ms>0&&' · '+r.ms+' ms'}</small><div className="my-4 whitespace-pre-wrap">{r.text}</div>
 <div className="flex gap-3"><button onClick={()=>copy(r.text)}><Copy size={15}/> Copy</button>{group==='meetings'?<button onClick={()=>exportMd(r.text)}>Export Markdown</button>:<button onClick={()=>{const from=prompt('Misheard words',r.text);if(from){const to=prompt('Correct spelling');if(to)save('aliases',from,to).then(()=>window.alert('Alias saved')).catch(alertError)}}}>Teach alias</button>}</div></article>)}</>
}
function App(){
 const [page,go]=useState(0),[prefs,set]=useState<Record<string,string>>({})
 const [items,history]=useState<Entry[]>([]),[model,installed]=useState(false),[progress,percent]=useState(-1)
 const [state,record]=useState(''),[notes,write]=useState(''),[provider,choose]=useState('groq'),[token,key]=useState('')
 const [engine,backend]=useState('Standby')
 const refresh=()=>list<Entry>('history').then(history).catch(alertError)
 useEffect(()=>{
 list<Pair>('settings').then(x=>set(Object.fromEntries(x))).catch(alertError)
 void refresh()
 invoke<boolean>('model',{action:'status'}).then(installed).catch(alertError)
 const subs=[listen<number>('progress',e=>percent(e.payload)),listen<string>('notes',e=>{record('');write(e.payload)}),listen('recording',()=>record('Recording')),listen('complete',refresh),listen<string>('backend',e=>backend(e.payload)),listen('stopped',()=>backend('Standby'))]
 return()=>{for(const sub of subs)void sub.then(stop=>stop())}
 },[])
 function pref(k:string,value:string){save('settings',k,value).then(()=>set(old=>({...old,[k]:value}))).catch(alertError)}
 function select(k:string,title:string,opts:string[]){return <label className="row">{title}<select value={prefs[k]??opts[0]} onChange={e=>pref(k,e.target.value)}>{opts.map(o=><option key={o}>{o}</option>)}</select></label>}
 function field(k:string,title:string){return <label className="row">{title}<input key={prefs[k]} defaultValue={prefs[k]} onBlur={e=>{if(e.target.value!==prefs[k]&&e.target.value)pref(k,e.target.value)}}/></label>}
 const count=items.reduce((s,r)=>s+r.text.trim().split(/\s+/).length,0)
 const mean=items.length?Math.round(items.reduce((s,r)=>s+r.ms,0)/items.length):0
 return <div className="shell"><aside><div className="logo"><img src="/riko.png" alt=""/>Riko Flow</div>
 {icons.map((Icon,i)=><button key={i} onClick={()=>go(i)} className={page===i?'active':''}><Icon size={17}/>{nav[i]}</button>)}
 <footer><small>Recognition</small><strong>{prefs.stt??'local'} · {engine}</strong><small>History {prefs.retention??'off'}</small></footer></aside>
 <main><section><small>RIKO FLOW　/　WORKSPACE</small><h1>{nav[page]}</h1>
 <div hidden={page!==0}>
 <p>Preview here or switch to a text field. Hold Ctrl + Win and speak.</p>
 <Capture/>
 <div className="stats">{[[count,'Saved words'],[Math.round(count/40),'Typing minutes¹'],[mean?mean+' ms':'—','Mean release time']].map(([n,label])=><article key={label}><strong>{n}</strong><small>{label}</small></article>)}</div>
 <small>¹ Estimated at 40 WPM across up to 200 saved dictations.</small>
 {mean>0&&<article><h2>Recent latency</h2><div className="bars">{items.slice(0,40).reverse().map(i=><i key={i.id} title={i.ms+' ms'} style={{height:Math.max(3,70*i.ms/Math.max(...items.map(x=>x.ms)))}}/>)}</div></article>}</div>
 {page===1&&<Archive group="history"/>}
 {page===2&&<><article>{select('retention','Save transcripts and meetings locally',['off','on'])}<p>Off prevents new entries. Existing records stay on this device.</p></article><Collection group="privacy_rules" title="Privacy rules" hint="Match part of an executable or title. Private forces offline processing and skips history. Deny blocks capture." options={['private','deny','local','no log']}/><Collection group="app_profiles" title="Writing style" hint="Longer matches take priority. Professional and code styles guide AI cleanup." options={['casual','professional','code','raw']}/></>}
 {page===3&&<><article>
 <h2>English speech</h2>
 <p>Choose vocabulary for your English accent. Mixed English includes Delhi, Los Angeles and London. Your own terms take priority.</p>
 <label className="row">Regional vocabulary<select value={prefs.english_region??'Mixed English'} onChange={e=>pref('english_region',e.target.value)}>
 <option value="Mixed English">Mixed English</option>
 <option value="Indian English">India · Delhi</option>
 <option value="American English">United States · Los Angeles</option>
 <option value="British English">Britain · London</option>
 <option value="Personal only">Personal only</option>
 </select></label>
 {select('english_spelling','Spelling',['As recognised','India','US','UK'])}
 {select('punctuation','Sentence punctuation',['Commas only','Final period','Original'])}
 {select('speech_search','Local recognition',['Fast','Careful'])}
 <p>Careful compares more possible phrases and can take longer. Changes apply on the next hold. Code and raw styles keep their punctuation.</p>
 {model&&!/^en([-_]|$)/i.test(prefs.language??'')&&<p>Set the language to en in Engines to use English preferences. Pause and re-enable the shortcut after changing language.</p>}
 </article><Collection group="dictionary" title="Dictionary" hint="Your names and terms guide local and cloud recognition. Changes apply on the next hold."/><Collection group="aliases" title="Phonetic aliases" hint="Teach your preferred wording. Short corrections also guide local recognition."/><Collection group="snippets" title="Voice snippets" hint="Speak the trigger by itself. Templates support {{date}} and {{clipboard}}."/></>}
 {page===4&&<><article><h2>Local meeting notes</h2><p>Captures the default mic and speaker output. Get permission from everyone first. History is {prefs.retention??'off'}.</p>
 <button className="primary mt-4" disabled={state==='Finishing…'} onClick={()=>{const start=!state;record(start?'Starting…':'Finishing…');invoke('meeting',{start}).catch(e=>{record('');alertError(e)})}}>{state?state+' · Stop':'Start recording'}</button>
 {notes&&<><pre className="my-5">{notes}</pre><div className="flex gap-3"><button onClick={()=>copy(notes)}>Copy</button><button onClick={()=>exportMd(notes)}>Export .md</button></div></>}</article><Archive group="meetings"/></>}
 {page===5&&<><article><h2>Routing</h2><p>Cloud recognition sends audio. AI editing sends text and nearby context. Local rules override both. Pause and re-enable the shortcut after changing models.</p>
 {select('stt','Recognition',['local','groq','openai','deepgram','custom'])}{select('cleanup','Editing',['rules','groq','openai','ollama','custom'])}
 {field('language','Language code (multilingual models)')}{select('translate','Translate to English (Whisper)',['off','on'])}
 {field('endpoint','Custom HTTPS base URL')}{field('stt_model','Custom audio model')}{field('cleanup_model','Ollama or custom editor model')}</article>
 <article><h2>Windows Credential Manager</h2><form onSubmit={e=>{e.preventDefault();save('credentials',provider,token).then(()=>{key('');window.alert('Key saved')}).catch(alertError)}}><select value={provider} onChange={e=>{choose(e.target.value);key('')}}>{['groq','openai','deepgram','custom'].map(n=><option key={n}>{n}</option>)}</select><input required type="password" autoComplete="off" value={token} placeholder="API key" onChange={e=>key(e.target.value)}/><button>Save key</button></form></article>
 <article><h2>Local Whisper</h2><p>{model?'Large v3 Turbo Q5 · multilingual':'Tiny English · bundled'} · {engine}</p>
 {progress>=0?<progress className="w-full" max="100" value={progress}/>:<button className="mt-4" onClick={()=>{percent(0);invoke<boolean>('model',{action:model?'remove':'install'}).then(installed).catch(alertError).finally(()=>percent(-1))}}><Download size={16}/>{model?'Remove Turbo and use Tiny':'Install verified Turbo · 574 MB'}</button>}</article></>}
 {page===6&&<article><h2>Default Windows microphone</h2><p>The shortcut is active on launch. The microphone opens only during dictation or meetings. Change the default input in Windows to switch microphones. Close the window to keep the shortcut in the tray. Right-click the tray icon to quit.</p>
 {['Hold Ctrl + Win · Dictate','Release either key · Stop recording','Release both keys · Insert text'].map(s=><div key={s} className="row">{s}</div>)}</article>}
 </section></main></div>
}
createRoot(document.getElementById('root')!).render(hud?<Hud/>:<App/>)



