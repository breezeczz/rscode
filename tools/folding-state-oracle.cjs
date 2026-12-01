// Run the original FoldingModel suite and record FoldingController state at each edit and restore.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const source=String.raw`import {createTextModel} from './src/vs/editor/test/common/testTextModel.ts';
import {Selection} from './src/vs/editor/common/core/selection.ts';
import {HiddenRangeModel} from './src/vs/editor/contrib/folding/browser/hiddenRangeModel.ts';
import {LanguageFeatureDebounceService} from './src/vs/editor/common/services/languageFeatureDebounce.ts';
import {NullLogService} from './src/vs/platform/log/common/log.ts';
import {URI} from './src/vs/base/common/uri.ts';
import {Range} from './src/vs/editor/common/core/range.ts';
import {EditorOptions} from './src/vs/editor/common/config/editorOptions.ts';
import {FoldingModel} from './src/vs/editor/contrib/folding/browser/foldingModel.ts';
import {FoldingRegions} from './src/vs/editor/contrib/folding/browser/foldingRanges.ts';
import {FoldingDecorationProvider} from './src/vs/editor/contrib/folding/browser/foldingDecorations.ts';
import {FoldingController, toSelectedLines} from './src/vs/editor/contrib/folding/browser/folding.ts';
import {computeRanges} from './src/vs/editor/contrib/folding/browser/indentRangeProvider.ts';

require('./src/vs/editor/contrib/folding/test/browser/foldingModel.test.ts');
const data={settings:[],sequences:[],limits:[],delays:[]};
const dump = r => Array.from({length:r.length},(_,i)=>r.toFoldRange(i));
const region=(a,b,c=false,source=0,type=undefined)=>({startLineNumber:a,endLineNumber:b,isCollapsed:c,source,type});
suite('native folding state comparisons',()=>{
 test('built-product folding debounce window, provider changes and eviction',()=>{
    const syntaxProvider={}, registry={all:m=>m.syntax?[syntaxProvider]:[]};
    const service=new LanguageFeatureDebounceService(new NullLogService(),{isBuilt:true,isExtensionDevelopment:false});
    const timing=service.for(registry,'Folding',{min:200});
    const model=(id,syntax)=>({id:'model-'+id,syntax,uri:URI.file('/docs/'+id)});
    function record(id,syntax,elapsed=null){
       const m=model(id,syntax);
       const delay=elapsed===null?timing.get(m):timing.update(m,elapsed);
       data.delays.push({id,syntax,elapsed,delay});
    }
    record(1,false);for(const n of [0,700,150,611,444,900,20000,99999,150000,200000])record(1,false,n);
    record(1,true);record(1,true,77);record(1,false);
    for(let id=2;id<63;id++){record(id,false,id*41);if(id%5===0)record(1,true);}
    for(const id of [1,2,16,20,31,61,81])for(const syntax of [false,true])record(id,syntax);
 });
 test('validate controller options',()=>{
  const keys=['folding','foldingStrategy','foldingMaximumRegions','foldingImportsByDefault','unfoldOnClickAfterEndOfLine'];
  for(const input of [{},{folding:false,foldingStrategy:'indentation',foldingMaximumRegions:3,foldingImportsByDefault:true,unfoldOnClickAfterEndOfLine:true},
      {folding:'false',foldingStrategy:'other',foldingMaximumRegions:90000},{foldingMaximumRegions:'123x'},{foldingMaximumRegions:11.8}]){
    const out=keys.map(k=>EditorOptions[k].validate(input[k]));
    data.settings.push({input,out});
  }
 });
 test('bounded indentation provider chooses shallow ranges first and recognizes language markers',()=>{
   for(const ext of ['rs','json','jsonc','txt'])for(const limit of [10,15,5000]){
    const lines=Array.from({length:20},(_,i)=>['block '+i,'    nested','        body','end']).flat();
    lines.splice(3,0,'// #region m','data','// #endregion');
    const m=createTextModel(lines.join('\n'));
    const markers=ext==='txt'?undefined:{start:/^\s*\/\/\s*#?region\b/,end:/^\s*\/\/\s*#?endregion\b/};
    const ranges=computeRanges(m,false,markers,{limit,update(){}});
    data.limits.push({ext,limit,lines,ranges:dump(ranges)});
    m.dispose();
   }
 });
 test('capture live tracked ranges, restore checksums and preserve selection and one-shot import state',async()=>{
   for(const eol of ['\n','\r\n'])for(const provider of ['indent','syntax']){
    const lines=['// pre','outer 😀 {','  子 one','  inner {','    content','  }','  next','}','after','tail','last'];
    const m=createTextModel(lines.join(eol));
    const decorations=new FoldingDecorationProvider({changeDecorations:f=>m.changeDecorations(f),removeDecorations:ids=>m.deltaDecorations(ids,[])});
    const fm=new FoldingModel(m,decorations);
    const hidden=new HiddenRangeModel(fm);
    const ctl=Object.create(FoldingController.prototype);
    Object.assign(ctl,{editor:{getModel:()=>m},_isEnabled:true,_currentModelHasFoldedImports:false,
      rangeProvider:{id:provider},foldingModel:fm,hiddenRangeModel:hidden,getFoldingModel:()=>Promise.resolve(fm),reveal(){}});
    const steps=[];
    function record(args){
      steps.push({args,regions:dump(fm.regions),state:ctl.saveViewState()});
    }
    function supply(ranges,selected=[],foldImports=false){
      const r=FoldingRegions.fromFoldRanges(ranges);
      if(foldImports&&!ctl._currentModelHasFoldedImports)ctl._currentModelHasFoldedImports=r.setCollapsedAllOfType('imports',true);
      fm.update(r,toSelectedLines(selected.map(startLineNumber=>({startLineNumber}))));
      record(['supply',ranges,selected,foldImports]);
    }
    function post(ranges){
      fm.updatePost(FoldingRegions.fromFoldRanges(ranges));record(['post',ranges]);
    }
    function edit(parts){
      const edits=parts.map(([start,end,text,forceMoveMarkers])=>({range:Range.fromPositions(m.getPositionAt(start),m.getPositionAt(end)),text,forceMoveMarkers}));
      m.applyEdits(edits);
      record(['edit',parts]);
    }
    function restore(state){ctl.restoreViewState(state);record(['restore',state]);}
    function offset(line,col){return m.getOffsetAt({lineNumber:line,column:col});}
    const start=[region(2,8,true),region(4,6,true,1),region(9,10,false,1)];
    post(start);
    const original=structuredClone(ctl.saveViewState());
    edit([[0,0,'leading'+eol,false],[offset(9,6),offset(9,6),eol+'more',true]]);
    const shifted=structuredClone(ctl.saveViewState());
    supply([region(3,9),region(5,7),region(10,12)],[]);
    post([]);restore(shifted);
    edit([[offset(4,1),offset(4,1),'changed ',false]]);
    post([]);restore(shifted);restore(original);
    restore({collapsedRegions:[{startLineNumber:1,endLineNumber:3},{startLineNumber:5,endLineNumber:8,isCollapsed:false,source:1},{startLineNumber:9,endLineNumber:10,isCollapsed:null,source:null,checksum:null},{startLineNumber:-8,endLineNumber:1},{startLineNumber:0,endLineNumber:3},{startLineNumber:1,endLineNumber:99999},{startLineNumber:6,endLineNumber:6}]});
    const imported=[region(1,3,false,0,'imports'),region(5,8,false,0,'imports'),region(9,11)];
    post([]);supply(imported,[],true);
    supply(imported,[2],true);
    const imports=structuredClone(ctl.saveViewState());
    post([]);restore(imports);supply(imported,[],true);
    post([region(2,8,true),region(3,5,true,1)]);
    edit([[offset(2,m.getLineMaxColumn(2)),offset(2,m.getLineMaxColumn(2)),eol+'edge',false]]);
    edit([[offset(5,1),offset(9,m.getLineMaxColumn(9)),'replacement',true]]);
    post([region(1,8,true),region(3,6,true),region(9,10,true)]);
    const selections=[[1,1,4,1],[4,1,2,1],[10,1,9,1],[6,1,6,1]].map(s=>new Selection(...s));
    const encode=ss=>ss.map(s=>[m.getOffsetAt(s.getSelectionStart()),m.getOffsetAt(s.getPosition())]);
    const before=encode(selections);hidden.adjustSelections(selections);
    record(['adjust',before,encode(selections)]);
    for(const anchors of [[1,3,3,9],[4,4,10],[5]]){
      ctl.editor.getSelections=()=>anchors.map(n=>new Selection(n,1,n,1));
      ctl.revealCursor();await Promise.resolve();
      record(['reveal',anchors]);
    }
    hidden.dispose();
    data.sequences.push({lines,eol,provider,steps});
    fm.dispose();m.dispose();
   }
 });
});
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_FOLD_STATE,JSON.stringify(data)+'\n'));`;
async function main(){
 const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-fold-state-'));
 try {
  const bundle=path.join(tmp,'suite.cjs');
  await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',outfile:bundle,loader:{'.css':'empty','.ttf':'empty','.svg':'text'},external:['sinon'],nodePaths:[deps],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}}});
  const r=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',bundle],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_FOLD_STATE:output}});
  if(r.status!==0)throw Error('Folding state comparisons failed');
 } finally { fs.rmSync(tmp,{recursive:true,force:true}); }
}
main().catch(e=>{console.error(e);process.exitCode=1});
