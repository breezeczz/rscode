const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const dir=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-decorations-'));
const source=`
import {IntervalTree,SENTINEL,getNodeColor} from './src/vs/editor/common/model/intervalTree.ts';
import {TextModel} from './src/vs/editor/common/model/textModel.ts';
let name='';setup(function(){name=this.currentTest.fullTitle()});
const all={trees:[],deltas:[]};const seen=new WeakMap,ids=new WeakMap;let counter=0;
function id(node){if(!ids.has(node))ids.set(node,++counter);return ids.get(node)}
const takeTree=(tree)=>{
 const out=[];function visit(n,shift){if(n===SENTINEL)return;out.push([id(n),n.left===SENTINEL?0:id(n.left),n.right===SENTINEL?0:id(n.right),getNodeColor(n),shift+n.start,shift+n.end,n.maxEnd,n.delta]);visit(n.left,shift);visit(n.right,shift+n.delta);}
 visit(tree.root,0);return out;
};
for(const op of ['insert','delete','acceptReplace']){
 const original=IntervalTree.prototype[op];IntervalTree.prototype[op]=function(...args){
 if(!seen.has(this)){const trace={name,steps:[]};seen.set(this,trace);all.trees.push(trace);}
 let command;if(op==='insert'){const n=args[0];command=[op,id(n),n.start,n.end,n.options?.stickiness??1,!!n.options?.collapseOnReplaceEdit];}
 else if(op==='delete'){command=[op,id(args[0])]}else{command=[op,...args]}
 const r=original.apply(this,args);seen.get(this).steps.push([command,takeTree(this)]);return r;
 };
}
const setEOL=TextModel.prototype.setEOL;
TextModel.prototype.setEOL=function(eol,...args){
 const old=this.getValue();const result=setEOL.call(this,eol,...args);
 const newEOL=this.getEOL();if(old!==this.getValue())for(const t of Object.values(this._decorationsTree)){
 const trace=seen.get(t);if(trace)trace.steps.push([['eol',old,newEOL],takeTree(t)]);}
 return result;
};
function options(o){const pick={};for(const k of ['description','className','inlineClassName','isWholeLine','showIfCollapsed','glyphMarginClassName','linesDecorationsClassName','stickiness','collapseOnReplaceEdit','affectsFont','hoverMessage','hoverMessageCopyContent','fontSize','fontFamily','fontWeight','fontStyle','before','after','overviewRuler','minimap','lineHeight'])if(o?.[k]!=null)pick[k]=o[k];return pick;}
function state(m){return Object.values(m._decorations).map(n=>{const r=m.getDecorationRange(n.id);return {id:n.id,owner:n.ownerId,a:m.getOffsetAt(r.getStartPosition()),b:m.getOffsetAt(r.getEndPosition()),opts:options(n.options)};});}
const delta=TextModel.prototype._deltaDecorationsImpl;
TextModel.prototype._deltaDecorationsImpl=function(owner,old,next,suppress){
 const before=state(this);const changes=next.map(d=>({range:[d.range.startLineNumber,d.range.startColumn,d.range.endLineNumber,d.range.endColumn],opts:options(d.options)}));
 const result=delta.call(this,owner,old,next,suppress);all.deltas.push({name,text:this.getValue(),owner,old:old.slice(),changes,before,after:state(this),result:result.slice(),suppress:!!suppress});return result;
};
require('./src/vs/editor/test/common/model/intervalTree.test.ts');
require('./src/vs/editor/test/common/model/modelDecorations.test.ts');
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_DECORATIONS,JSON.stringify(all)+'\\n'));
`;
require(path.join(deps,'esbuild')).buildSync({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',outfile:path.join(dir,'tests.cjs'),nodePaths:[deps],external:['sinon'],tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}}});
const result=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--ui','tdd','--reporter','dot',path.join(dir,'tests.cjs')],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_DECORATIONS:output}});process.exitCode=result.status??1;

