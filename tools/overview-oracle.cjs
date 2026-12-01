// Feed the pinned overview tests' view geometry through DecorationsOverviewRuler's actual canvas renderer.
const fs=require('node:fs'),os=require('node:os'),path=require('node:path');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(s=>path.resolve(s));
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-ruler-'));
const source=`
import {DecorationsOverviewRuler,Settings} from './src/vs/editor/browser/viewParts/overviewRuler/decorationsOverviewRuler.ts';
import {OverviewRulerDecorations} from './src/vs/editor/common/viewModel/viewModelImpl.ts';
import {OverviewZoneManager} from './src/vs/editor/common/viewModel/overviewZoneManager.ts';
const cases=[];
function observe(domWidth,domHeight,dpi,lanes,lineHeight,outerHeight,firstOffset,dec,cursors){
  const width=Math.trunc(domWidth*dpi),height=Math.trunc(domHeight*dpi);
  const [x,w]=Settings.prototype._initLanes(1,width,lanes);
  const real=new OverviewRulerDecorations();
  const css=c=>'#'+c.toString(16).padStart(8,'0');
  for(const [color,z,start,end,lane] of dec)real.accept(css(color),z,start,end,lane);
  const rects=[];
  const ctx={fillStyle:'',clearRect(){},fillRect(x,y,w,h){rects.push([parseInt(this.fillStyle.slice(1),16),x,y,w,h])}};
  const ruler=Object.create(DecorationsOverviewRuler.prototype);
  Object.assign(ruler,{_settings:{canvasWidth:width,canvasHeight:height,pixelRatio:dpi,lineHeight,overviewRulerLanes:lanes,x,w},_actualShouldRender:2,
    _context:{viewModel:{getAllOverviewRulerDecorations:()=>real.asArray},viewLayout:{getScrollHeight:()=>outerHeight,getVerticalOffsetForLineNumber:n=>firstOffset+(n-1)*lineHeight}},
    _domNode:{setDisplay(){},setBackgroundColor(){},domNode:{getContext:()=>ctx}},_cursorPositions:cursors.map(([line,color])=>({position:{lineNumber:line},color:css(color)}))});
  ruler._render();
  cases.push({width,height,dpi,lanes,lineHeight,outerHeight,firstOffset,dec,cursors,rects});
}
const orig=OverviewZoneManager.prototype.resolveColorZones;
OverviewZoneManager.prototype.resolveColorZones=function(){
  const result=orig.call(this);
  observe(this._domWidth,this._domHeight,this._pixelRatio,3,this._lineHeight,this._outerHeight,this._getVerticalOffsetForLine(1),this._zones.map((s,i)=>[Number(s.color),0,s.startLineNumber,s.endLineNumber,1<<(i%3)]),[]);
  return result;
};
require('./src/vs/editor/test/common/view/overviewZoneManager.test.ts');
suite('rsCode overview ruler drawing comparisons',()=>{
 for(const dpi of [1,1.5,2])for(const lanes of [0,1,2,3])test('scale '+dpi+' lanes '+lanes,()=>{
 const d=[[0xa0a0a0ff,2,1,1,2],[0xd186167e,0,2,2,5],[0xa0a0a0ff,9,2,2,2],[0xd186167e,0,4,4,5],[0xa0a0a0ff,2,30,31,1],[0xa0a0a0ff,2,88,90,6],[0xd186167e,0,1000,1000,7]];
 observe(14,327,dpi,lanes,19,19000,0,d,[[1,0xaeafadb3],[2,0xaeafadb3],[26,0xfefefeb3],[1000,0xaeafadb3]]);
 });
});
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_RULER,JSON.stringify(cases)+'\\n'));
`;
async function main(){
 const bundle=path.join(temp,'suite.cjs');
 await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',outfile:bundle,loader:{'.css':'empty'},external:['sinon'],nodePaths:[deps],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'observe-render',setup(b){
  b.onLoad({filter:/[\\/](?:decorationsOverviewRuler|viewModelImpl)\.ts$/},a=>({contents:fs.readFileSync(a.path,'utf8')+'\nexport {'+(a.path.endsWith('viewModelImpl.ts')?'OverviewRulerDecorations':'Settings')+'};',loader:'ts',resolveDir:path.dirname(a.path)}));
 }}]});
 const run=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',bundle],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_RULER:output}});
 if(run.status!==0)throw Error('Overview ruler suite failed');
 fs.unlinkSync(bundle);fs.rmdirSync(temp);
}
main().catch(e=>{console.error(e);process.exitCode=1;});
