// Run the pinned editor state suite and observe asynchronous in-place replacement through the real editor worker.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const source=String.raw`import {withAsyncTestCodeEditor} from './src/vs/editor/test/browser/testCodeEditor.ts';
import {EditorExtensionsRegistry} from './src/vs/editor/browser/editorExtensions.ts';
import {EditorWorker} from './src/vs/editor/common/services/editorWebWorker.ts';
import {DEFAULT_WORD_REGEXP} from './src/vs/editor/common/core/wordHelper.ts';
import {Selection} from './src/vs/editor/common/core/selection.ts';
import {Range} from './src/vs/editor/common/core/range.ts';
import {BasicInplaceReplace} from './src/vs/editor/common/languages/supports/inplaceReplaceSupport.ts';
import './src/vs/editor/contrib/inPlaceReplace/browser/inPlaceReplace.ts';
require('./src/vs/editor/contrib/editorState/test/browser/editorState.test.ts');
const sinon=require('sinon');
const data={values:[],actions:[],timer:null,stale:[]};
const ctrlID='editor.contrib.inPlaceReplaceController';
const ctor=EditorExtensionsRegistry.getEditorContributions().find(c=>c.id===ctrlID).ctor;
const actions=[...EditorExtensionsRegistry.getEditorActions()].filter(a=>a.id.startsWith('editor.action.inPlaceReplace.'));
const selection=(e,m)=>e.getSelections().map(s=>[m.getOffsetAt(s.getSelectionStart()),m.getOffsetAt(s.getPosition())]);
const snapshot=(e,m)=>({text:m.getValue(),cs:selection(e,m)});
const marks=m=>m.getAllDecorations().filter(d=>d.options.description==='in-place-replace').map(d=>[m.getOffsetAt(d.range.getStartPosition()),m.getOffsetAt(d.range.getEndPosition()),d.options.className,d.options.stickiness]);
function service(m,worker,delay){
 const invoke=(resource,r,up)=>{
    worker.$acceptNewModel({url:resource.toString(),lines:m.getLinesContent(),EOL:m.getEOL(),versionId:m.getVersionId()});
    return worker.$navigateValueSet(resource.toString(),r,up,DEFAULT_WORD_REGEXP.source,DEFAULT_WORD_REGEXP.flags);
 };
 return {canNavigateValueSet:()=>true,navigateValueSet:(...args)=>delay?delay(()=>invoke(...args)):invoke(...args)};
}
suite('native value replacement',()=>{
 test('numeric conversion and directional value sets',()=>{
  const words=['',' ','0','-0','-1','12','1.2','-1.0004','00.99','-.23','.001','1e3','1e-7','1E+19','1000000000000000100','1e309','Infinity','+Infinity','-Infinity','inf','NaN','0x0','0x01','0b0','0o0','0o9','2n','0.2x','+00.1',' 1 ','\ufeff0\u00a0','\u00851','1.','1e','true','false','True','False','Private','Public','Friend','ReadOnly','Partial','Protected','WriteOnly','public','protected','private','PRIVATE','TRUE','none','0'.repeat(310)+'1','0.'.padEnd(311,'0')+'1'];
  for(let n=0;n<310;n++)words.push('0.'+'0'.repeat(n)+'7');
  for(const value of words)for(const next of [false,true]){
   const r=BasicInplaceReplace.INSTANCE.navigateValueSet(new Range(1,1,1,value.length+1),value,null,null,next);
   data.values.push([value,next,r?.value??null]);
  }
 });
 test('registered actions, edits, cursor state, decorations and undo',async()=>{
  for(const [text,cs] of [
   ['let n = 19;',[[8,8]]],['let n = 19;',[[9,9]]],['let n = 19;',[[10,10]]],
   ['let n = 19;',[[8,10]]],['let n = 19;',[[10,8]]],['let n = 0;',[[8,9]]],
   ['x true false',[[3,3]]],['x True False',[[4,4]]],['x private',[[2,9]]],['x Public',[[4,4]]],
   ['some 1.05 end',[[5,9]]],['some 1.05 end',[[7,8]]],['-2, 0.05',[[0,2]]],['-2, 0.05',[[3,3]]],
   ['0x3e7 NaN',[[0,5]]],['one\n23',[[1,5]]],['',[[0,0]]],['true, false',[[1,1],[7,7]]],
   ['x readOnly',[[4,4]]],['文😀 -0.05\r\nfalse',[[5,10]]],['Infinity',[[0,8]]],
   ['p 0.00000000000000000000001',[[2,27]]],['numbers 101',[[11,11]]],['none',[[4,4]]],
  ])for(const action of actions){
   await withAsyncTestCodeEditor(text,{},async(editor)=>{
     const m=editor.getModel(), w=new EditorWorker(),ctl=new ctor(editor,service(m,w));
     editor.setSelections(cs.map(([a,z])=>Selection.fromPositions(m.getPositionAt(a),m.getPositionAt(z))));
     const before=snapshot(editor,m),changes=[];
     const sub=m.onDidChangeContent(e=>changes.push(e.changes.map(c=>[c.rangeOffset,c.rangeLength,c.text])));
     await action.run(null,{getContribution:()=>ctl});sub.dispose();
     const after=snapshot(editor,m),mark=marks(m);let undo,redo;
     if(changes.length){m.undo();undo=snapshot(editor,m);m.redo();redo=snapshot(editor,m);}
     data.actions.push({id:action.id,before,after,changes,mark,undo,redo});
     ctl.decorationRemover?.cancel();ctl.dispose();w.dispose();
   });
  }
 });
 test('decoration removal is delayed and a new replacement restarts its timer',async()=>{
   await withAsyncTestCodeEditor('100',{},async e=>{
    const m=e.getModel(),w=new EditorWorker(),ctl=new ctor(e,service(m,w));
    const clock=sinon.useFakeTimers({toFake:['setTimeout','clearTimeout']});
    try{const trace=[];await ctl.run('replace',true);trace.push(marks(m));
    await clock.tickAsync(349);trace.push(marks(m));
    await ctl.run('replace',true);trace.push(marks(m));await clock.tickAsync(1);trace.push(marks(m));
    await clock.tickAsync(348);trace.push(marks(m));await clock.tickAsync(1);trace.push(marks(m));
    data.timer=trace;
    }finally{clock.restore();ctl.dispose();w.dispose();}
   });
 });
 test('ignore stale positions, stale model versions and superseded replies',async()=>{
   for(const change of ['cursor','edit','supersede'])await withAsyncTestCodeEditor('true 12',{},async e=>{
    const m=e.getModel(),w=new EditorWorker(),pending=[];
    const ctl=new ctor(e,service(m,w,fn=>new Promise(resolve=>pending.push(async()=>resolve(await fn())))));
    const first=ctl.run('a',true);await Promise.resolve();
    let second;if(change==='cursor')e.setPosition(m.getPositionAt(2));if(change==='edit')m.applyEdits([{range:new Range(1,8,1,8),text:'!'}]);
    if(change==='supersede')second=ctl.run('b',false);
    await Promise.resolve();for(const done of pending)await done();await Promise.all([first,second]);
    data.stale.push({change,after:snapshot(e,m),mark:marks(m)});
    ctl.decorationRemover?.cancel();ctl.dispose();w.dispose();
   });
 });
});
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.VALUE_FIXTURE,JSON.stringify(data)+'\n'));`;
async function main(){
 const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-inplace-'));
 try {
  const bundle=path.join(tmp,'suite.cjs');
  await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',outfile:bundle,loader:{'.css':'empty','.ttf':'empty','.svg':'text'},external:['sinon'],nodePaths:[deps],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}}});
  const r=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',bundle],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,VALUE_FIXTURE:output}});
  if(r.status!==0)throw Error('In-place replacement comparisons failed');
 } finally { fs.rmSync(tmp,{recursive:true,force:true}); }
}
main().catch(e=>{console.error(e);process.exitCode=1});




