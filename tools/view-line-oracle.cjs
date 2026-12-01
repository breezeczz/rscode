const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-viewlines-'));
const source=`
import {createModelLineProjection} from './src/vs/editor/common/viewModel/modelLineProjection.ts';
import {ModelLineProjectionData} from './src/vs/editor/common/modelLineProjectionData.ts';
const cases=[];const seen=new Set();let name='';setup(function(){name=this.currentTest.fullTitle()});
globalThis.captureLine=(projection,model,line)=>{
 const p=projection.getProjectionData();if(!p||!projection.isVisible())return;
 const text=model.getLineContent(line),injections=(p.injectionOffsets??[]).map((offset,i)=>({offset,text:p.injectionOptions[i].content,width:p.injectionOptions[i].widthInEm,stops:p.injectionOptions[i].cursorStops??0}));
 const data={name,text,injections,breaks:p.breakOffsets.slice(),columns:p.breakOffsetsVisibleColumn.slice(),indent:p.wrappedTextIndentLength};
 const key=JSON.stringify(data);if(seen.has(key))return;seen.add(key);
 const rows=[];for(let i=0;i<p.getOutputLineCount();i++){
 const min=p.getMinOutputOffset(i),max=p.getMaxOutputOffset(i),body=projection.getViewLineContent(model,line,i);
 const coordinates=[];for(let c=min;c<=max;c++)coordinates.push([c,p.translateToInputOffset(i,c),...Array.from({length:5},(_,a)=>{const n=p.normalizeOutputPosition(i,c,a);return[n.outputLineIndex,n.outputOffset]})]);
 rows.push({min,max,body,coordinates});}
 cases.push({...data,rows});
};
require('./src/vs/editor/test/browser/viewModel/modelLineProjection.test.ts');
suiteTeardown(()=>{
 for(const stops of [[0,0],[1,2],[3,3]]){
 const data=new ModelLineProjectionData([2,2],[{content:'X',cursorStops:stops[0]},{content:'YZ',cursorStops:stops[1]}],[3,7],[3,7],1);
 const p=createModelLineProjection(data,true);globalThis.captureLine(p,{getLineContent:()=>'abcd',getValueInRange:()=>''},1);}
 require('node:fs').writeFileSync(process.env.RSCODE_VIEW_LINES,JSON.stringify(cases)+'\\n');
});
`;
async function main(){await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',loader:{'.css':'empty'},outfile:path.join(temp,'tests.cjs'),nodePaths:[deps],external:['sinon'],logLevel:'warning',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'observe-view-projection',setup(build){build.onLoad({filter:/[\\/]modelLineProjection\.ts$/},args=>{
 const contents=fs.readFileSync(args.path,'utf8')+'\nfor(const key of ["getViewLineContent","getViewLinesData"]){const original=ModelLineProjection.prototype[key];ModelLineProjection.prototype[key]=function(model,line,...args){globalThis.captureLine?.(this,model,line);return original.call(this,model,line,...args)}}';return{contents,loader:'ts',resolveDir:path.dirname(args.path)};});}}]});
 const res=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',path.join(temp,'tests.cjs')],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_VIEW_LINES:output}});process.exitCode=res.status??1;
}main().catch(e=>{console.error(e);process.exitCode=1});

