// Run the unmodified LineHeightsManager and LinesLayout suites and capture their public calls.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-heights-'));
const source=`
import {LineHeightsManager,CustomLineHeightData} from './src/vs/editor/common/viewLayout/lineHeights.ts';
import {LinesLayout} from './src/vs/editor/common/viewLayout/linesLayout.ts';
import {ScrollbarState} from './src/vs/base/browser/ui/scrollbar/scrollbarState.ts';
import {BareFontInfo} from './src/vs/editor/common/config/fontInfo.ts';
import {EditorZoom} from './src/vs/editor/common/config/editorZoom.ts';
import {ViewZones} from './src/vs/editor/browser/viewParts/viewZones/viewZones.ts';
import {withTestCodeEditor} from './src/vs/editor/test/browser/testCodeEditor.ts';
import {Range} from './src/vs/editor/common/core/range.ts';
import {EditorExtensionsRegistry} from './src/vs/editor/browser/editorExtensions.ts';
import './src/vs/editor/contrib/fontZoom/browser/fontZoom.ts';
const result={heights:[],layouts:[],insertions:[],scrollbars:[],zoom:[],zones:[]},traces=new WeakMap(),busy=new WeakSet();
let name='';setup(function(){name=this.currentTest.fullTitle()});
globalThis.beginHeightTrace=(m,type,args)=>{const trace={name,args:structuredClone(args),steps:[]};result[type].push(trace);traces.set(m,trace);};
const record=(instance,step)=>traces.get(instance)?.steps.push(structuredClone(step));
const h=LineHeightsManager.prototype,l=LinesLayout.prototype;
for(const method of ['insertOrChangeCustomLineHeight','removeCustomLineHeight','heightForLineNumber','getAccumulatedLineHeightsIncludingLineNumber','onLinesInserted','onLinesDeleted']){
 const fn=h[method];h[method]=function(...args){const value=fn.apply(this,args);record(this,[method,args,value??null]);return value;};
}
const descriptor=Object.getOwnPropertyDescriptor(h,'defaultLineHeight');
Object.defineProperty(h,'defaultLineHeight',{...descriptor,set(value){descriptor.set.call(this,value);record(this,['default',[value],null])}});
const ws=v=>({id:v.id,afterLineNumber:v.afterLineNumber,ordinal:v.ordinal,height:v.height,minWidth:v.minWidth});
for(const method of Object.getOwnPropertyNames(l).filter(k=>/^(get|has|is|on|set)/.test(k))){
 const fn=l[method];if(typeof fn!=='function')continue;
 l[method]=function(...args){
  if(busy.has(this))return fn.apply(this,args);busy.add(this);
  try {const value=fn.apply(this,args);record(this,[method,args,method==='getWhitespaces'?value.map(ws):(value??null)]);return value;}
  finally{busy.delete(this);}
 };
}
for(const [method,ops] of [['changeWhitespace',['insertWhitespace','changeOneWhitespace','removeWhitespace']],['changeLineHeights',['insertOrChangeCustomLineHeight','removeCustomLineHeight']]]){
 const fn=l[method];l[method]=function(cb){
 const steps=[];const value=fn.call(this,accessor=>{
  const wrapped=Object.fromEntries(ops.map(op=>[op,(...args)=>{const v=accessor[op](...args);steps.push([op,args,v??null]);return v;}]));
  return cb(wrapped);
 });record(this,[method,steps,value]);return value;};
}
const find=LinesLayout.findInsertionIndex;LinesLayout.findInsertionIndex=function(arr,n,ord){
 const v=find.call(this,arr,n,ord);result.insertions.push([arr.map(w=>[w.afterLineNumber,w.ordinal]),n,ord,v]);return v;
};
const refresh=ScrollbarState.prototype._refreshComputedValues;
ScrollbarState.prototype._refreshComputedValues=function(){
 refresh.call(this);
 const offsets=[0,1,20,43.5,109,250];result.scrollbars.push({args:[this._arrowSize,this._scrollbarSize,this._oppositeScrollbarSize,this._visibleSize,this._scrollSize,this._scrollPosition],measure:[this.getRectangleLargeSize(),this.getRectangleSmallSize(),this.isNeeded(),this.getSliderSize(),this.getSliderPosition()],points:offsets.map(x=>[x,this.getDesiredScrollPositionFromOffset(x),this.getDesiredScrollPositionFromOffsetPaged(x),this.getDesiredScrollPositionFromDelta(x)])});
};
require('./src/vs/base/test/browser/ui/scrollbar/scrollbarState.test.ts');
require('./src/vs/editor/test/common/viewLayout/lineHeights.test.ts');
require('./src/vs/editor/test/common/viewLayout/linesLayout.test.ts');
suite('rsCode native viewport comparisons',()=>{
 test('view zone anchoring and hidden areas',()=>withTestCodeEditor(['abcdefghijklmno','hidden','hidden','abcdefghijklmnopq','end'],{wordWrap:'wordWrapColumn',wordWrapColumn:8,wrappingIndent:'none'},(e,v)=>{
 v.setHiddenAreas([new Range(2,1,3,7)],{});
 const controller=Object.create(ViewZones.prototype);controller._lineHeight=19;controller._context={viewModel:v};
 for(const zone of [{afterLineNumber:0,heightInLines:1.5,minWidthInPx:77},{afterLineNumber:1},{afterLineNumber:2,showInHiddenAreas:true},{afterLineNumber:2,afterColumn:2},{afterLineNumber:3},{afterLineNumber:4,afterColumn:9,afterColumnAffinity:0,heightInPx:21,ordinal:4},{afterLineNumber:4,afterColumn:9,afterColumnAffinity:1},{afterLineNumber:99,heightInLines:0.5}]){
   result.zones.push({zone,props:controller._computeWhitespaceProps(zone),ordinal:controller._getZoneOrdinal(zone)});
 }
 }));
 test('deterministic interleaved height changes',()=>{
 let seed=1731;const pick=n=>((seed=(Math.imul(seed,1664525)+1013904223)>>>0)%n);
 const h=new LineHeightsManager(19,[]);
 for(let i=0;i<240;i++){
 const n=1+pick(18),id='region'+pick(9),op=pick(7);
 if(op<3)h.insertOrChangeCustomLineHeight(id,n,n+pick(5),4.5+pick(100));else if(op===3)h.removeCustomLineHeight(id);
 else if(op===4)h.onLinesInserted(n,n+pick(3));else if(op===5)h.onLinesDeleted(n,n+pick(3));
 else for(let r=1;r<=22;r++){h.heightForLineNumber(r);h.getAccumulatedLineHeightsIncludingLineNumber(r);}
 }
 });
 test('font zoom and row height settings',()=>{
 const actions=EditorExtensionsRegistry.getEditorActions();EditorZoom.setZoomLevel(0);
 for(const id of ['fontZoomOut','fontZoomOut','fontZoomReset','fontZoomIn','fontZoomIn','fontZoomReset']){
  actions.find(a=>a.id==='editor.action.'+id).run(null,null);
  for(const [size,h] of [[14,0],[12,1.5],[14,0.2],[18,22],[6,8],[20,3],[22,150]]){
   const f=BareFontInfo._create('Consolas','normal',size,'normal','normal',h,0,1,false);
   result.zoom.push({id,level:EditorZoom.getZoomLevel(),size,h,font:f.fontSize,height:f.lineHeight});
  }
 }
 for(const level of [-9,0,25]){EditorZoom.setZoomLevel(level);const f=BareFontInfo._create('Consolas','normal',14,'normal','normal',0,0,1,false);result.zoom.push({level:EditorZoom.getZoomLevel(),size:14,h:0,font:f.fontSize,height:f.lineHeight});}
 EditorZoom.setZoomLevel(0);
 new ScrollbarState(0,14,0,480,3838,511);new ScrollbarState(0,14,0,500,300,0);
 });
 test('partial lines, overlapping heights, padding and gaps',()=>{
 const m=new LinesLayout(15,19,3,7,[new CustomLineHeightData('a',2,4,28.5),new CustomLineHeightData('b',4,4,42),new CustomLineHeightData('c',8,9,9.5)]);
 m.changeWhitespace(a=>{a.insertWhitespace(0,1,7,10);a.insertWhitespace(4,0,23,10);a.insertWhitespace(4,2,5,25);});
 for(const y of [-2,0,3,9,10,21,50,57,105,128,155,200,302,310]){
   m.getLinesViewportData(y,y+70);m.getWhitespaceAtVerticalOffset(y);m.getWhitespaceViewportData(y,y+70);
   m.getLineNumberAtOrAfterVerticalOffset(y);m.isAfterLines(y);m.isInTopPadding(y);m.isInBottomPadding(y);
 }
 for(let n=1;n<=15;n++){m.getVerticalOffsetForLineNumber(n,true);m.getVerticalOffsetAfterLineNumber(n,true);m.getLineHeightForLineNumber(n);}
 });
 test('large vertical coordinates and staged changes to repeated IDs',()=>{
 const m=new LinesLayout(1000000,19,0,0,[new CustomLineHeightData('x',24300,24304,32.3)]);
 m.getLinesViewportData(600003,600078);m.getLinesViewportData(18000013,18000410);
 const h=new LineHeightsManager(19,[]);h.insertOrChangeCustomLineHeight('a',1,5,14);h.insertOrChangeCustomLineHeight('a',4,6,12);h.insertOrChangeCustomLineHeight('b',4,7,33);h.onLinesDeleted(3,5);h.onLinesInserted(3,4);h.removeCustomLineHeight('a');
 for(let n=1;n<=10;n++){h.heightForLineNumber(n);h.getAccumulatedLineHeightsIncludingLineNumber(n);}
 });
});
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_HEIGHTS,JSON.stringify(result)+'\\n'));
`;
async function main(){
 const bundle=path.join(tmp,'heights.cjs');
 await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',outfile:bundle,nodePaths:[deps],external:['sinon'],loader:{'.css':'empty'},logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'observe-layout-construction',setup(b){
 b.onLoad({filter:/[\\/]viewLayout[\\/](lineHeights|linesLayout)\.ts$/},a=>{
 const height=a.path.endsWith('lineHeights.ts'),marker=height?'this.insertOrChangeCustomLineHeight(data.decorationId, data.startLineNumber, data.endLineNumber, data.lineHeight);\n\t\t}':'this._instanceId = strings.singleLetterHash(++LinesLayout.INSTANCE_COUNT);';
 const text=fs.readFileSync(a.path,'utf8');if(!text.includes(marker))throw Error('Unexpected pinned layout source');
 return {contents:text.replace(marker,marker+"\nglobalThis.beginHeightTrace?.(this,'"+(height?'heights':'layouts')+"',Array.from(arguments));"),loader:'ts',resolveDir:path.dirname(a.path)};});
 }}]});
 const run=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',bundle],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_HEIGHTS:output}});
 if(run.status!==0)throw Error('Upstream layout tests failed');
 fs.unlinkSync(bundle);fs.rmdirSync(tmp);
}
main().catch(e=>{console.error(e);process.exitCode=1;});
