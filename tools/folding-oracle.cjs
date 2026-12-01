// Record inputs and outputs from the pinned implementation as its own Mocha suites run.
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const {spawnSync} = require('node:child_process');
const [root,dependencies,output] = process.argv.slice(2).map(p=>path.resolve(p));
const esbuild = require(path.join(dependencies,'esbuild'));
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-folding-'));
const folder='src/vs/editor/contrib/folding';
const source=`
import {FoldingRegions} from './${folder}/browser/foldingRanges.ts';
import {getLanguageService} from 'vscode-json-languageservice';
import {TextDocument} from 'vscode-languageserver-textdocument';
import {sanitizeRanges} from './${folder}/browser/syntaxRangeProvider.ts';
const data={indent:[],merge:[],hidden:[],syntax:[],actions:[],markers:[],json:[]};
let name='';
setup(function(){name=this.currentTest.fullTitle()});
const all=r=>Array.isArray(r)?structuredClone(r):Array.from({length:r.length},(_,i)=>r.toFoldRange(i));
globalThis.recordComputed=(model,offSide,markers,limit,out)=>{
 const rx=r=>[r.source,r.flags];const regions=all(out);
 data.indent.push({name,lines:model.getLinesContent(),tabSize:model.getOptions().tabSize,offSide,markers:markers?[rx(markers.start),rx(markers.end)]:null,limit:limit?.limit??5000,regions,
 parents:regions.map((_,i)=>out.getParentIndex(i)),containing:Array.from({length:model.getLineCount()},(_,i)=>out.findRange(i+1))});
};
const merge=FoldingRegions.sanitizeAndMerge;
FoldingRegions.sanitizeAndMerge=function(a,b,maximum,selection){
 const prev=all(b);const next=all(a);
 const selected=[];if(selection)for(let i=1;i<=Math.max(0,...next.map(r=>r.endLineNumber+1));i++)if(selection.startsInside(i,i))selected.push(i);
 const out=merge.call(this,a,b,maximum,selection);
 data.merge.push({name,previous:prev,provided:next,maximum,selected,result:structuredClone(out)});return out;
};
require('./${folder}/test/browser/indentRangeProvider.test.ts');
require('./${folder}/test/browser/indentFold.test.ts');
require('./${folder}/test/browser/foldingRanges.test.ts');
import {HiddenRangeModel} from './${folder}/browser/hiddenRangeModel.ts';
const updateHidden=HiddenRangeModel.prototype.updateHiddenRanges;
HiddenRangeModel.prototype.updateHiddenRanges=function(){
 const result=updateHidden.call(this);
 data.hidden.push({name,total:this._foldingModel.textModel.getLineCount(),regions:all(this._foldingModel.regions),hidden:this.hiddenRanges.map(r=>[r.startLineNumber,r.endLineNumber])});
 return result;
};
globalThis.recordSyntax=(ranges,limit,out)=>data.syntax.push({name,ranges,limit:limit.limit,result:all(out)});
globalThis.recordAction=(op,model,args,before,returned)=>{
 data.actions.push({name,op,before,lines:model.textModel.getLinesContent(),args:args.map(v=>v instanceof RegExp?{regex:v.source,flags:v.flags}:v),after:all(model.regions),returned});
};
globalThis.recordMarker=(before,stick,collapse,edit,after)=>{if(name.includes('IntervalTree 2'))data.markers.push({before,stick,collapse,edit,after});};
require('./${folder}/test/browser/hiddenRangeModel.test.ts');
require('./${folder}/test/browser/syntaxFold.test.ts');
require('./src/vs/editor/test/common/model/intervalTree.test.ts');
suiteTeardown(()=>{
 const service=getLanguageService({});
 for(const text of ['{\u005cn"a":[\u005cn{\u005cn"x":123\u005cn}\u005cn]\u005cn}', '// #region A\u005cn/* a\u005cn b */\u005cn// #endregion', '{\u005cn"bracket":"} \\" {"\u005cn}', '/* unterminated\u005cn{\u005cn"x":2\u005cn}', '[\u005cn[]\u005cn]']){
 const doc=TextDocument.create('file:///file.json','json',1,text);
 const result=service.getFoldingRanges(doc,{}).map(r=>({start:r.startLine+1,end:r.endLine+1,rank:0,kind:{value:r.kind}}));
 data.json.push({text,result:all(sanitizeRanges(result,{limit:5000,update(){}}))});
 }
 require('node:fs').writeFileSync(process.env.RSCODE_FOLD_FIXTURE,JSON.stringify(data)+'\\n');
});
`;
async function main(){
 await esbuild.build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',
 outfile:path.join(temp,'folding.cjs'),loader:{'.css':'empty'},nodePaths:[dependencies],external:['sinon'],logLevel:'warning',
 tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},
 plugins:[{name:'record-indent-ranges',setup(build){build.onLoad({filter:/[\\/]indentRangeProvider\.ts$/},args=>{
 const original=fs.readFileSync(args.path,'utf8');
 const contents=original.replace('export function computeRanges(', 'function computeOriginalRanges(')
 + '\nexport function computeRanges(...args) {const result=computeOriginalRanges(...args);globalThis.recordComputed(args[0],args[1],args[2],args[3],result);return result;}';
 return {contents,loader:'ts',resolveDir:path.dirname(args.path)};
 });
 const wrap=(args,names,body)=>{
 let source=fs.readFileSync(args.path,'utf8');for(const fn of names){
 const needle='export function '+fn+'(';if(!source.includes(needle))throw Error('missing upstream '+fn);
 source=source.replace(needle,'function original_'+fn+'(')+ '\nexport function '+fn+'(...args){'+body(fn)+'}';
 }return {contents:source,loader:'ts',resolveDir:path.dirname(args.path)};
 };
 build.onLoad({filter:/[\\/]syntaxRangeProvider\.ts$/},args=>wrap(args,['sanitizeRanges'],fn=>"const ranges=structuredClone(args[0]);const out=original_"+fn+"(...args);globalThis.recordSyntax(ranges,args[1],out);return out;"));
 build.onLoad({filter:/[\\/]foldingModel\.ts$/},args=>wrap(args,['setCollapseStateLevelsDown','setCollapseStateLevelsUp','setCollapseStateUp','setCollapseStateAtLevel','setCollapseStateForRest','setCollapseStateForMatchingLines','setCollapseStateForType','toggleCollapseState','getParentFoldLine','getPreviousFoldLine','getNextFoldLine'],fn=>"const m=args[1]?.regions?args[1]:args[0];const before=Array.from({length:m.regions.length},(_,i)=>m.regions.toFoldRange(i));const out=original_"+fn+"(...args);globalThis.recordAction('"+fn+"',m,args.filter(a=>a!==m),before,out);return out;"));
 build.onLoad({filter:/[\\/]intervalTree\.ts$/},args=>wrap(args,['nodeAcceptEdit'],fn=>"const n=args[0],b=[n.start,n.end],s=getNodeStickiness(n),c=getCollapseOnReplaceEdit(n);original_"+fn+"(...args);globalThis.recordMarker?.(b,s,c,args.slice(1),[n.start,n.end]);"));
 }}]});
 const result=spawnSync(process.execPath,[path.join(dependencies,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',path.join(temp,'folding.cjs')],{stdio:'inherit',env:{...process.env,NODE_PATH:dependencies,RSCODE_FOLD_FIXTURE:output}});
 process.exitCode=result.status??1;
}
main().catch(err=>{console.error(err);process.exitCode=1});
