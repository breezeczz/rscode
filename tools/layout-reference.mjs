// Capture geometry from the isolated reference window started by tools/layout-check.ps1.
import fs from 'node:fs';
const [port,directory,scene='editor']=process.argv.slice(2);
const pages=await (await fetch('http://127.0.0.1:'+Number(port)+'/json/list')).json();
const page=pages.find(p=>p.type==='page' && p.url.includes('rscode-reference-1.148') && p.url.includes('workbench.html'));
if(!page)throw Error('The fixed reference workbench is not open');
const ws=new WebSocket(page.webSocketDebuggerUrl);await new Promise(r=>ws.onopen=r);
let serial=0;const replies=new Map();ws.onmessage=({data})=>{const m=JSON.parse(data);if(replies.has(m.id)){replies.get(m.id)(m);replies.delete(m.id);}};
const rpc=(method,params={})=>new Promise(resolve=>{const id=++serial;replies.set(id,resolve);ws.send(JSON.stringify({id,method,params}));});
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const key=async(key,code,vk,modifiers)=>{const p={key,code,windowsVirtualKeyCode:vk,modifiers};await rpc('Input.dispatchKeyEvent',{...p,type:'rawKeyDown'});await rpc('Input.dispatchKeyEvent',{...p,type:'keyUp'});};
const scale=Number(process.argv[5]||1);
await rpc('Emulation.setDeviceMetricsOverride',{width:1100,height:740,deviceScaleFactor:scale,mobile:false});await sleep(300);
const get=async expression=>(await rpc('Runtime.evaluate',{expression,returnByValue:true})).result.result.value;
const state=await get("({groups:document.querySelectorAll('.editor-group-container').length, explorer:!!document.querySelector('.explorer-viewlet'), sash:document.querySelector('.primary-sidebar-sash')?.getBoundingClientRect().x})");
const invoke=async(command)=>{await key('F1','F1',112,0);await sleep(150);await rpc('Input.insertText',{text:command});await sleep(170);await key('Enter','Enter',13,0);await sleep(170);};
if(state.groups>1) await invoke('View: Join All Editor Groups');
if(!state.explorer) await key('E','KeyE',69,10);
await sleep(120);
// Reproduce the initial sidebar width at a fresh 1100-DIP window: min(300, width / 4).
const sash=await get("document.querySelector('.primary-sidebar-sash')?.getBoundingClientRect().x");
if(typeof sash==='number' && Math.abs(sash-323)>0.5){
 const mouse=(type,x,buttons)=>rpc('Input.dispatchMouseEvent',{type,x,y:250,button:'left',buttons,clickCount:1});
 await mouse('mousePressed',sash+2,1);await mouse('mouseMoved',325,1);await mouse('mouseReleased',325,0);
 await sleep(150);
}
if(scene==='split')await key('\\','Backslash',220,2);
if(scene==='search')await key('H','KeyH',72,10);
await sleep(450);
const expression=`(() => ({dpi:devicePixelRatio,viewport:[innerWidth,innerHeight],parts:Object.fromEntries(
[...document.querySelectorAll('.monaco-workbench .part, .editor-group-container, .editor-group-container .title, .breadcrumbs-control, .monaco-editor .margin, .activitybar .action-item')].filter(e=>e.offsetWidth && e.offsetHeight).map(e=>{
 const r=e.getBoundingClientRect();return [e.id||e.className,[r.x,r.y,r.width,r.height,getComputedStyle(e).backgroundColor]];}))}))()`;
const geometry=(await rpc('Runtime.evaluate',{expression,returnByValue:true})).result.result.value;
fs.mkdirSync(directory,{recursive:true});fs.writeFileSync(directory+'/'+scene+'.json',JSON.stringify(geometry,null,2));
const screenshot=await rpc('Page.captureScreenshot',{format:'png'});if(screenshot.result)fs.writeFileSync(directory+'/'+scene+'.png',Buffer.from(screenshot.result.data,'base64'));
console.log(JSON.stringify(geometry));ws.close();
