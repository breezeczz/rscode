// Run the pinned glyph-lane, layout and word-wrap indicator suites. Capture computed results
// from the original view parts, including DOM rectangles after request arbitration.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(s=>path.resolve(s));
const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-margin-'));
const source=`
import {GlyphMarginLanesModel} from './src/vs/editor/common/viewModel/glyphLanesModel.ts';
import {GlyphMarginWidgets,DedupOverlay,DecorationToRender} from './src/vs/editor/browser/viewParts/glyphMargin/glyphMargin.ts';
import {createFastDomNode} from './src/vs/base/browser/fastDomNode.ts';
import {View} from './src/vs/editor/browser/view.ts';
import {Range} from './src/vs/editor/common/core/range.ts';
import {Position} from './src/vs/editor/common/core/position.ts';
import {CoreNavigationCommands} from './src/vs/editor/browser/coreCommands.ts';
import {withTestCodeEditor} from './src/vs/editor/test/browser/testCodeEditor.ts';
import {MouseTargetFactory} from './src/vs/editor/browser/controller/mouseTarget.ts';
import {EditorLayoutInfoComputer,EditorOption,RenderLineNumbersType} from './src/vs/editor/common/config/editorOptions.ts';
import {WordWrapIndicatorOverlay} from './src/vs/editor/browser/viewParts/wordWrapIndicator/wordWrapIndicator.ts';
import {FoldingDecorationProvider} from './src/vs/editor/contrib/folding/browser/foldingDecorations.ts';
const data={lanes:[],layout:[],indicators:[],glyphs:[],overlays:[],folds:[],hits:[],widgets:[],fixedWrap:[],selection:[],projected:[]};
let trace;setup(()=>{trace=null});
const proto=GlyphMarginLanesModel.prototype,reset=proto.reset,push=proto.push,get=proto.getLanesAtLine;
function step(m,op){if(!trace){trace=[];data.lanes.push(trace)}trace.push({op,required:m.requiredLanes,sample:Array.from({length:13},(_,i)=>get.call(m,i))});}
proto.push=function(l,r,p){const v=push.call(this,l,r,p);step(this,['push',l,r.startLineNumber,r.endLineNumber,!!p]);return v;};
proto.reset=function(n){const v=reset.call(this,n);step(this,['reset',n]);return v;};
proto.getLanesAtLine=function(n){if(!trace)step(this,['get',n]);return get.call(this,n);};
const compute=EditorLayoutInfoComputer.computeLayout;
EditorLayoutInfoComputer.computeLayout=function(o,e){
 const out=compute.call(this,o,e);
 const val=k=>o.get(EditorOption[k]);
 data.layout.push({input:{showGlyph:val('glyphMargin'),lineHeight:e.lineHeight,laneCount:e.glyphMarginDecorationLaneCount,digits:e.lineNumbersDigitCount,minDigits:val('lineNumbersMinChars'),digitWidth:e.maxDigitWidth,showNumbers:val('lineNumbers').renderType!==RenderLineNumbersType.Off,
 folding:val('folding'),controls:val('showFoldingControls'),base:val('lineDecorationsWidth'),minimapLeft:out.minimap.minimapLeft===0?out.minimap.minimapWidth:0},out:[out.glyphMarginLeft,out.glyphMarginWidth,out.lineNumbersLeft,out.lineNumbersWidth,out.decorationsLeft,out.decorationsWidth,out.contentLeft]});return out;
};
const prepare=WordWrapIndicatorOverlay.prototype.prepareRender;
WordWrapIndicatorOverlay.prototype.prepareRender=function(ctx){
 const value=prepare.call(this,ctx),a=ctx.visibleRange.startLineNumber,b=ctx.visibleRange.endLineNumber;
 const rows=Array.from({length:b-a+1},(_,i)=>{const n=a+i;return [ctx.viewportData.getViewLineContinuesWithWrappedLine(n),ctx.getLineHeightForLineNumber(n),this.render(a,n)]});
 const opts=this._context.configuration.options;
 data.indicators.push({enabled:this._options.wordWrapIndicator,column:opts.get(EditorOption.wrappingInfo).wrappingColumn,half:opts.get(EditorOption.fontInfo).typicalHalfwidthCharacterWidth,rows});return value;
};
require('./src/vs/editor/test/common/viewModel/glyphLanesModel.test.ts');
require('./src/vs/editor/test/browser/config/editorLayoutProvider.test.ts');
require('./src/vs/editor/test/browser/view/wordWrapIndicator.test.ts');
suite('rsCode original margin views',()=>{
 test('decorations projected through collapsed and soft-wrapped lines',()=>withTestCodeEditor(['abcdefghijklmno','hidden','invisible','abcdefghijklmnopq','end'],{wordWrap:'wordWrapColumn',wordWrapColumn:8,wrappingIndent:'none'},(e,v)=>{
  v.setHiddenAreas([new Range(2,1,3,10)],{});
  const model=v.model, items=[[1,9,1,9],[1,9,1,13],[1,2,1,9],[2,2,4,4],[1,5,3,5],[4,1,4,9],[4,9,5,2]];
  const ranges=[];for(const whole of [true,false])for(const coords of items){ranges.push({range:new Range(...coords),options:{description:'rs-margin-'+ranges.length,isWholeLine:whole,glyphMarginClassName:'custom'}});}
  const ids=model.deltaDecorations([],ranges);
  const all=v.getDecorationsInViewport(new Range(1,1,v.getLineCount(),v.getLineMaxColumn(v.getLineCount())));
  for(const actual of all){
    const name=actual.options.description;if(!name.startsWith('rs-margin-'))continue;
    const source=ranges[Number(name.split('-').pop())];data.projected.push({coords:[source.range.startLineNumber,source.range.startColumn,source.range.endLineNumber,source.range.endColumn],whole:source.options.isWholeLine,rows:[actual.range.startLineNumber,actual.range.endLineNumber]});
  }
  model.deltaDecorations(ids,[]);
 }));
 test('whole-line selection gestures across soft wraps and hidden lines',()=>withTestCodeEditor(['a line','abcdefghijklmnop','fold','hidden','','last'],{wordWrap:'wordWrapColumn',wordWrapColumn:8,wrappingIndent:'none'},(e,v)=>{
  v.setHiddenAreas([new Range(4,1,4,9)],{});
  const m=v.model,off=p=>m.getOffsetAt(p);
  for(const [start,row] of [[true,2],[false,4],[false,1],[false,3],[true,5],[false,2],[true,6],[false,1]]){
    const before=v.getPrimaryCursorState().modelState.selectionStart;
    const viewPosition=new Position(row,1),position=v.coordinatesConverter.convertViewPositionToModelPosition(viewPosition);
    (start?CoreNavigationCommands.LineSelect:CoreNavigationCommands.LineSelectDrag).runCoreEditorCommand(v,{position,viewPosition,source:'mouse'});
    const after=v.getPrimaryCursorState().modelState;
    data.selection.push({text:m.getValue(),row,start,before:[off(before.getStartPosition()),off(before.getEndPosition())],cursor:[off(after.selection.getSelectionStart()),off(after.selection.getPosition())],origin:[off(after.selectionStart.getStartPosition()),off(after.selectionStart.getEndPosition())]});
  }
 }));
 test('fixed wrapping column and native hit comparison',()=>withTestCodeEditor(['abcdefghijklmnopqrstuvwxyz1234567890',''],{wordWrap:'wordWrapColumn',wordWrapColumn:14},(e,v)=>{
  for(let row=1;row<=v.getLineCount();row++)data.fixedWrap.push([v.getLineContent(row),v.model.getOffsetAt(v.coordinatesConverter.convertViewPositionToModelPosition(new Position(row,2)))]);
 }));
 test('glyph widget changes and three-way gutter hit test',()=>{
 const part=Object.create(GlyphMarginWidgets.prototype);Object.assign(part,{_widgets:{},domNode:createFastDomNode(document.createElement('div')),setShouldRender(){}});
 const pos={lane:1,zIndex:2,range:new Range(1,1,2,1)};const el=document.createElement('div'),widget={getId:()=>'x',getPosition:()=>pos,getDomNode:()=>el};
 part.addWidget(widget);data.widgets.push(['add',part.getWidgets().length,el.style.display,el.getAttribute('widgetId')]);
 for(const p of [pos,{...pos,lane:3},{...pos,lane:3,zIndex:4}])data.widgets.push(['set',p.lane,p.zIndex,part.setWidgetPosition(widget,p)]);
 part.removeWidget(widget);data.widgets.push(['remove',part.getWidgets().length,el.parentElement===null]);
 const m=new GlyphMarginLanesModel(6);m.push(1,new Range(1,1,2,1));m.push(3,new Range(2,1,3,1));
 const ctx={getFullLineRangeAtCoord:y=>({isAfterLines:y>4,range:new Range(y,1,y,1)}),lineHeight:19,layoutInfo:{glyphMarginLeft:0,glyphMarginWidth:38,lineNumbersWidth:38},viewModel:{coordinatesConverter:{convertViewPositionToModelPosition:p=>p},glyphLanes:m}};
 for(const row of [1,2,3,5])for(const x of [0,18,19,37,38,39,75,76,77,97]){
 const hit=MouseTargetFactory._hitTestMargin(ctx,{isInMarginArea:true,target:{classList:{contains:()=>true}},relativePos:{x},mouseVerticalOffset:row,fulfillMargin:(type,pos,range,detail)=>({type,lane:detail.glyphMarginLane??null})});
 data.hits.push({row,x,...hit});}
 });
 test('persisted lanes survive reset, including a smaller logical model',()=>{
 const lanes=new GlyphMarginLanesModel(10);
 lanes.push(3,new Range(9,1,10,1),true);lanes.reset(2);lanes.push(1,new Range(1,1,2,1));lanes.reset(12);lanes.push(2,new Range(1,1,11,1),true);
 });
 test('lane arbitration and pixel geometry',()=>{
 const dec=[[1,3,1,0,'b',false],[2,3,1,2,'a',false],[2,3,1,2,'a',false],[2,2,1,2,'B',false],[2,4,3,0,'c',false],[4,4,2,-1,'d',true]];
 const widgets=[[1,2,1,1,'one'],[3,4,3,0,'two'],[3,4,3,0,'three'],[4,4,2,-2,'covered']];
 const map=[1,2,2,3,4]; const lanes=new GlyphMarginLanesModel(4);
 const span=(a,b)=>new Range(a,1,b,2);
 const modelDec=dec.map(([a,b,l,z,c,persist])=>({range:span(a,b),options:{glyphMargin:{position:l,persistLane:persist},glyphMarginClassName:c,zIndex:z}}));
 const coords={convertViewPositionToModelPosition:p=>({lineNumber:map[p.lineNumber-1]}),convertModelRangeToViewRange:r=>span(map.indexOf(r.startLineNumber)+1,map.lastIndexOf(r.endLineNumber)+1)};
 const part=Object.create(GlyphMarginWidgets.prototype),box=document.createElement('div');
 Object.assign(part,{_glyphMargin:true,_widgets:{},_managedDomNodes:[],_lineHeight:19,_glyphMarginLeft:5,_context:{viewLayout:{getLineHeightForLineNumber:n=>n===3?31:19},viewModel:{coordinatesConverter:coords,glyphLanes:lanes}},domNode:createFastDomNode(box)});
 for(const [a,b,l,z,id] of widgets)part._widgets[id]={widget:{},preference:{range:span(a,b),lane:l,zIndex:z},domNode:createFastDomNode(document.createElement('div')),renderInfo:null};
 View.prototype._computeGlyphMarginLanes.call({_context:{viewModel:{model:{getAllMarginDecorations:()=>modelDec,validateRange:r=>r},glyphLanes:lanes}},_glyphMarginWidgets:part});
 part._glyphMarginDecorationLaneCount=lanes.requiredLanes;part._glyphMarginWidth=lanes.requiredLanes*19;
 for(const [start,end] of [[1,5],[3,4],[5,5],[2,2]]){
 const tops=Array.from({length:end-start+1},(_,i)=>3+i*23);
 const ctx={visibleRange:span(start,end),getDecorationsInViewport:()=>modelDec.map(d=>({...d,range:coords.convertModelRangeToViewRange(d.range)})),viewportData:{startLineNumber:start,relativeVerticalOffset:tops},getLineHeightForLineNumber:n=>n===3?31:19};
 part.prepareRender(ctx);part.render(ctx);
 const rect=el=>[el.style.left,el.style.top,el.style.width,el.style.height].map(parseFloat);
 data.glyphs.push({dec,widgets,map,start,end,required:lanes.requiredLanes,decOut:part._managedDomNodes.map(n=>[n.domNode.className.replace('cgmr codicon ',''),...rect(n.domNode)]),widgetOut:Object.entries(part._widgets).filter(([_,w])=>w.domNode.domNode.style.display!=='none').map(([id,w])=>[id,...rect(w.domNode.domNode)])});
 }
 });
 test('deduplicated line decorations and folding options',()=>{
 const input=[[1,3,'c','first',1],[2,4,'c','second',3],[2,2,'a',null,4],[3,6,'A','third',0],[8,10,'z',null,1]];
 for(const [a,b] of [[1,8],[3,5],[6,7],[9,10]]){
 const rows=DedupOverlay.prototype._render(a,b,input.map(v=>new DecorationToRender(...v))).map(row=>row.getDecorations().map(d=>[d.className,d.zIndex,d.tooltip]));
 data.overlays.push({a,b,input,rows});
 }
 const f=new FoldingDecorationProvider({});
 for(const controls of ['always','never','mouseover'])for(const highlight of [false,true])for(const collapsed of [false,true])for(const hidden of [false,true])for(const manual of [false,true]){
 f.showFoldingControls=controls;f.showFoldingHighlights=highlight;const o=f.getDecorationOption(collapsed,hidden,manual);
 data.folds.push({controls,highlight,collapsed,hidden,manual,out:[o.description,o.stickiness,o.firstLineDecorationClassName,o.afterContentClassName,o.className,o.linesDecorationsTooltip,!!o.minimap,!!o.isWholeLine]});
 }
 });
});
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_MARGIN,JSON.stringify(data)+'\\n'));
`;
async function main(){
const bundle=path.join(tmp,'tests.cjs');
await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,format:'cjs',platform:'node',loader:{'.css':'empty','.ttf':'empty','.svg':'text'},external:['sinon'],nodePaths:[deps],outfile:bundle,logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}}});
const run=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',bundle],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_MARGIN:output}});
if(run.status!==0)throw Error('Margin reference comparison failed');
fs.unlinkSync(bundle);fs.rmdirSync(tmp);
}
main().catch(e=>{console.error(e);process.exitCode=1;});
