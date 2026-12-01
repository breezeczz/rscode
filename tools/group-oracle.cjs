const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(s=>path.resolve(s));
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-groups-'));
const source=`
import {Registry} from './src/vs/platform/registry/common/platform.ts';
import {EditorExtensions} from './src/vs/workbench/common/editor.ts';
import {EditorGroupModel} from './src/vs/workbench/common/editor/editorGroupModel.ts';
const original=EditorGroupModel.prototype.serialize;let cases=[],name='';
const operations=[], identities=new WeakMap(), busy=new WeakSet();
let next=0;
const id=e=>{if(!e)return null;if(!identities.has(e))identities.set(e,++next);return identities.get(e)};
function state(g){return {editors:g.editors.map(id),mru:g.mru.map(id),selection:g.selection.map(id),transient:[...g.transient].map(id).sort((a,b)=>a-b),preview:id(g.preview),sticky:g.sticky,locked:g.locked};}
for(const op of ['openEditor','closeEditor','setActive','setSelection','moveEditor','pin','unpin','stick','unstick','setTransient','lock','setLabel','setIndex']){
 const method=EditorGroupModel.prototype[op];
 EditorGroupModel.prototype[op]=function(...args){
  if(busy.has(this))return method.apply(this,args);
  const before=state(this),opts=op==='openEditor'?args[1]??{}:{};
  const candidate=e=>e?id(this.findEditor(e,opts)?.[0]??e):null;
  const argsOut={};
  if(op==='lock')argsOut.value=args[0];
  else if(!['setLabel','setIndex'].includes(op))argsOut.editor=candidate(args[0]);
  if(op==='openEditor')Object.assign(argsOut,{index:opts.index,pinned:!!opts.pinned,sticky:!!opts.sticky,transient:!!opts.transient,active:!!opts.active,inactive:(opts.inactiveSelection??[]).map(candidate)});
  if(op==='closeEditor')Object.assign(argsOut,{context:args[1]??0,openNext:args[2]??true});
  if(op==='moveEditor')argsOut.index=args[1];
  if(op==='setTransient')argsOut.value=args[1];
  if(op==='setSelection')argsOut.inactive=args[1].map(candidate);
  const events=[];
  const emitter=this._onDidModelChange, emit=emitter.fire;
  emitter.fire=function(e){events.push({kind:e.kind,editor:e.editor?id(e.editor):undefined,index:e.editorIndex,old:e.oldEditorIndex,sticky:e.sticky,context:e.context});return emit.call(this,e);};
  busy.add(this);
  try{
   const result=method.apply(this,args);
   operations.push({name,op,args:argsOut,position:this.editorOpenPositioning??'right',recent:!!this.focusRecentEditorAfterClose,before,after:state(this),events});
   return result;
  }finally{busy.delete(this);emitter.fire=emit;}
 };
}
setup(function(){name=this.currentTest.fullTitle()});
EditorGroupModel.prototype.serialize=function(){
 const state=original.call(this);
 const registry=Registry.as(EditorExtensions.EditorFactory);
 const inputs=this.editors.map(e=>{const ser=registry.getEditorSerializer(e);const value=ser?.canSerialize(e)?ser.serialize(e):undefined;return typeof value==='string'?{id:e.typeId,value}:null;});
 const order=this.mru.map(e=>this.editors.indexOf(e));
 const preview=this.preview?this.editors.indexOf(this.preview):null;
 cases.push({name,inputs,order,preview,sticky:this.sticky,locked:this.locked,state:structuredClone(state)});return state;
};
require('./src/vs/workbench/test/browser/parts/editor/editorGroupModel.test.ts');
suiteTeardown(()=>{
 const fs=require('node:fs'),path=require('node:path');
 fs.writeFileSync(process.env.RSCODE_GROUP_FIXTURE,JSON.stringify(cases)+'\\n');
 fs.writeFileSync(path.join(path.dirname(process.env.RSCODE_GROUP_FIXTURE),'group-actions.json'),JSON.stringify(operations)+'\\n');
});
`;
require(path.join(deps,'esbuild')).buildSync({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',loader:{'.css':'empty','.svg':'text','.woff':'empty','.ttf':'empty'},outfile:path.join(temp,'group.cjs'),nodePaths:[deps],external:['sinon'],logLevel:'warning',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}}});
const res=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',path.join(temp,'group.cjs')],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_GROUP_FIXTURE:output}});process.exitCode=res.status??1;

