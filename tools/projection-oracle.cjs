const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,dependencies,output]=process.argv.slice(2).map(s=>path.resolve(s));
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-projection-'));
const esbuild=require(path.join(dependencies,'esbuild'));
const source=`
const cases=[];const seen=new Set();let name='';
setup(function(){name=this.currentTest.fullTitle()});
globalThis.recordProjection=(factory,tabSize,wrapColumn,fullWidth,indent,wordBreak,escaped,text,previous,injected,twoCell,result)=>{
 const pack=r=>r&&{breaks:r.breakOffsets.slice(),columns:r.breakOffsetsVisibleColumn.slice(),indent:r.wrappedTextIndentLength};
 const injections=(injected??[]).map(i=>({offset:i.column-1,text:i.options.content,width:i.options.widthInEm}));
 const sample={name,before:factory.testBefore,after:factory.testAfter,tabSize,wrapColumn,fullWidth,indent,keepAll:wordBreak==='keepAll',escaped,text,previous:pack(previous),injections,twoCell,result:pack(result)};
 const key=JSON.stringify(sample);if(seen.has(key))return;seen.add(key);
 if(result){const offsets=[...new Set([0,1,Math.floor(text.length/2),...result.breakOffsets.flatMap(n=>[n-1,n,n+1]),...injections.flatMap(i=>[i.offset-1,i.offset,i.offset+1]),text.length])].filter(i=>i>=0&&i<=text.length);
 sample.positions=offsets.map(i=>{const p=result.translateToOutputPosition(i);return [i,p.outputLineIndex,p.outputOffset,result.translateToInputOffset(p.outputLineIndex,p.outputOffset)]});
 }
 cases.push(sample);
};
require('./src/vs/editor/test/common/viewModel/monospaceLineBreaksComputer.test.ts');
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_WRAP_FIXTURE,JSON.stringify(cases)+'\\n'));
`;
async function main(){
 await esbuild.build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',outfile:path.join(temp,'wrap.cjs'),nodePaths:[dependencies],external:['sinon'],tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'record-projections',setup(build){
 build.onLoad({filter:/[\\/]monospaceLineBreaksComputer(\.test)?\.ts$/},args=>{
 let s=fs.readFileSync(args.path,'utf8');if(args.path.endsWith('.test.ts')){s=s.replace('return lineBreaksComputer.finalize()[0];','const actual=lineBreaksComputer.finalize()[0];globalThis.recordProjection(factory,tabSize,breakAfter,columnsForFullWidthChar,wrappingIndent,wordBreak,wrapOnEscapedLineFeeds,text,previousLineBreakData,injectedText,useTwoCellFullwidthCharacters,actual);return actual;');}
 else{s=s.replace('this.classifier = new WrappingCharacterClassifier','this.testBefore=breakBeforeChars;this.testAfter=breakAfterChars;this.classifier = new WrappingCharacterClassifier');}return{contents:s,loader:'ts',resolveDir:path.dirname(args.path)};
 });}}]});
 const res=spawnSync(process.execPath,[path.join(dependencies,'mocha/bin/mocha.js'),'--ui','tdd','--reporter','dot',path.join(temp,'wrap.cjs')],{stdio:'inherit',env:{...process.env,NODE_PATH:dependencies,RSCODE_WRAP_FIXTURE:output}});
 process.exitCode=res.status??1;
}main().catch(e=>{console.error(e);process.exitCode=1});
