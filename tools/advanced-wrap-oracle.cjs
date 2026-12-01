// Run the pinned DOMLineBreaksComputer in an isolated real Chromium renderer.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {pathToFileURL}=require('node:url');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const source=String.raw`import {withTestCodeEditor} from './src/vs/editor/test/browser/testCodeEditor.ts';
import {ScrollType} from './src/vs/editor/common/editorCommon.ts';
import {mainWindow} from './src/vs/base/browser/window.ts';
import {DOMLineBreaksComputerFactory} from './src/vs/editor/browser/view/domLineBreaksComputer.ts';
import {EditorOption,EditorOptions} from './src/vs/editor/common/config/editorOptions.ts';
import {FontMeasurementsImpl} from './src/vs/editor/browser/config/fontMeasurements.ts';
import {FontInfo,BareFontInfo} from './src/vs/editor/common/config/fontInfo.ts';
import {LineInjectedText} from './src/vs/editor/common/textModelEvents.ts';
const data=window.oracle={cases:[],edits:[],options:[],cells:[],controls:[],fonts:[],restore:[]};const cases=data.cases;
const proto=DOMLineBreaksComputerFactory.prototype,create=proto.createLineBreaksComputer;
proto.createLineBreaksComputer=function(ctx,f,tab,columns,indent,wordBreak,escaped,two){
 const worker=create.call(this,ctx,f,tab,columns,indent,wordBreak,escaped,two),requests=[];
 return {addRequest(n,prev){requests.push(n);worker.addRequest(n,prev);},finalize(){
  const results=worker.finalize();
  for(let i=0;i<requests.length;i++){
   const n=requests[i],p=results[i];
   const content=ctx.getLineContent(n);const offsets=[...new Set([0,1,Math.floor(content.length/2),content.length,...(p?.breakOffsets.slice(0,6)||[])].filter(i=>i<=content.length))];
   const points=p?offsets.map(i=>{const k=p.translateToOutputPosition(i);return [i,k.outputLineIndex,k.outputOffset,p.translateToInputOffset(k.outputLineIndex,k.outputOffset)];}):[];
   cases.push({points,features:f.fontFeatureSettings,variations:f.fontVariationSettings,spacing:f.letterSpacing,text:content,font:f.fontFamily,size:f.fontSize,weight:f.fontWeight,half:f.typicalHalfwidthCharacterWidth,full:f.typicalFullwidthCharacterWidth,space:f.spaceWidth,columns,indent,tab,keepAll:wordBreak==='keepAll',two,escaped,injections:(ctx.getLineInjectedText(n)||[]).map(x=>({offset:x.column-1,text:x.options.content,width:x.options.widthInEm??null})),out:p?{breaks:p.breakOffsets,visible:p.breakOffsetsVisibleColumn,indent:p.wrappedTextIndentLength}:null});
  }
  return results;
 }};
};
globalThis.recordCells=(input,actual)=>{
 const el=document.createElement('div');el.innerHTML=actual.html;
 data.cells.push({text:input.lineContent,enabled:input.useTwoCellFullwidthCharacters,limit:input.stopRenderingLineAfter,
   tokens:Array.from({length:input.lineTokens.getCount()},(_,i)=>input.lineTokens.getEndOffset(i)),
   centered:[...el.querySelectorAll('.mtkfullwidth')].map(s=>s.textContent)});
};
require('./src/vs/editor/test/common/viewLayout/viewLineRenderer.test.ts');
require('./src/vs/editor/test/browser/view/domLineBreaksComputer.test.ts');
suite('native advanced wrap comparisons',()=>{
 function fontInfo(family,size,weight,features,variations,spacing){
  const service=new FontMeasurementsImpl(),bare=BareFontInfo._create(family,weight,size,features,variations,22,spacing,1,true);
  try{const f=service.readFontInfo(mainWindow,bare);data.fonts.push({family,size,weight,features,variations,spacing,half:f.typicalHalfwidthCharacterWidth,full:f.typicalFullwidthCharacterWidth,space:f.spaceWidth,digit:f.maxDigitWidth,mono:f.isMonospace});return f;}finally{service.dispose();}
 }
 test('font shaping, language line breaks and indentation',()=>{
  const samples=[
   'iiiiiiii WWWWWWW WWW word next','abcdefghijklmnopqrstuvw','one    two   three   ','  \tabc\tdef ghi jkl\t',
   '    if (longVariableName) return alphaBeta;', '               too much indent here', '           ', '',
   '漢字仮名交じり文、句読点。終 abc','カタカナー AB中文DE한글', 'e\u0301cole 👩‍💻 flags 🇨🇳 🙂 suffix',
   'שלום עולם hello 123 مرحبا بالعالم','ภาษาไทยกรุงเทพมหานคร', 'https://site.com/foo/path?a=1&b=2',
   'abc-def/ghi_jkl+more', 'non\u00a0breaking word\u200bbreak end', '<foo>&amp;</foo> \\n XYZ',
   'a\0b\x1bc\u0085d\u2028e\u2029f\ufeffg', 'A\u00advariable\u00adwidth sample', 'A\t\t  \t B  C',
  ];
  for(const [family,size,weight] of [['Consolas',14,'normal'],['Segoe UI',16,'normal'],['Times New Roman',18,'bold']]){
   const info=fontInfo(family,size,weight,'"liga" off, "calt" off','normal',0);
   for(const [columns,indent,keep,two] of [[1,0,false,false],[6,0,false,false],[10,1,false,false],[15,2,false,false],[19,3,true,false],[8,1,true,true],[-1,2,false,false]]){
    const ctx={getLineContent:n=>samples[n-1],getLineInjectedText:()=>null};
    const w=DOMLineBreaksComputerFactory.create(mainWindow).createLineBreaksComputer(ctx,info,4,columns,indent,keep?'keepAll':'normal',true,two);
    samples.forEach((_,i)=>w.addRequest(i+1,null));w.finalize();
   }
   const text='  ab cde final ';
   for(const j of [[[0,'  ',1.2]],[[2,'',1.8],[2,'',.7]],[[3,'hint',2.7]],[[4,'',2],[5,'XX',1.3],[text.length,'',5]],[[4,'(漢)',null]],[[3,'',1],[4,'',1],[5,'',1]]])for(const columns of [-1,3,7,12]){
    const injected=j.map(([offset,content,widthInEm])=>new LineInjectedText(0,1,offset+1,widthInEm===null?{content}:{content,widthInEm},0));
    const ctx={getLineContent:()=>text,getLineInjectedText:()=>injected};
    const w=DOMLineBreaksComputerFactory.create(mainWindow).createLineBreaksComputer(ctx,info,4,columns,1,'normal',false,false);w.addRequest(1,null);w.finalize();
   }
  }
 });
 function info(family='Consolas',features='"liga" off, "calt" off',variations='normal',spacing=0){
  return new FontInfo({pixelRatio:1,fontFamily:family,fontWeight:'400',fontSize:16,fontFeatureSettings:features,fontVariationSettings:variations,lineHeight:23,letterSpacing:spacing,isMonospace:true,typicalHalfwidthCharacterWidth:8,typicalFullwidthCharacterWidth:16,spaceWidth:8,maxDigitWidth:8},false);
 }
 test('UTF-16 span splits, bidi, styled text and fixed-width boundaries',()=>{
  for(const [text,columns,injections] of [
   ['a'.repeat(16383)+'😀 tail',2741,[]],['<span> \u0000 <&> &amp; (normal)',8,[]],
   ['first مرحبا 你好 😀 שלום next',8,[[6,'',2.5],[6,'汉字',2],[12,'inlay',0]]],
   ['\t  value続き\ttext',9,[[1,'  ',1.5],[1,'',0.2]]],[' ',3,[[0,'XX',2],[1,'',1]]]
  ]){
   for(const [features,variations,spacing] of [['"liga" on, "calt" on',"'wght' 625",.8],['"kern" off','normal',-1.25]]){
    const ctx={getLineContent:()=>text,getLineInjectedText:()=>injections.length?injections.map(([at,content,widthInEm])=>new LineInjectedText(0,1,at+1,{content,widthInEm},0)):null};
    const w=DOMLineBreaksComputerFactory.create(mainWindow).createLineBreaksComputer(ctx,info('Segoe UI Variable',features,variations,spacing),8,columns,2,'normal',false,false);w.addRequest(1,null);w.finalize();
   }
  }
 });
 test('model edits and complete batched projections',()=>{
  let doc='first title here\r\n\twide 漢字 around 23\t words\r\n\r\n  final line before end\r\n';
  function measure(edits){
   for(const [lo,hi,s] of [...edits].sort((a,b)=>b[0]-a[0]))doc=doc.slice(0,lo)+s+doc.slice(hi);
   const lines=doc.split('\r\n'),first=cases.length;
   const ctx={getLineContent:n=>lines[n-1],getLineInjectedText:()=>null};
   const w=DOMLineBreaksComputerFactory.create(mainWindow).createLineBreaksComputer(ctx,info('Segoe UI'),4,9,1,'normal',false,false);
   lines.forEach((_,i)=>w.addRequest(i+1,null));w.finalize();data.edits.push({edits,first,count:lines.length});
  }
  measure([]);measure([[doc.indexOf('title'),doc.indexOf('title')+5,'narrowiiii'],[doc.indexOf('before'),doc.indexOf('before'),'👩‍💻 ']]);
  measure([[doc.indexOf('around'),doc.indexOf('around')+8,'X\r\n  Y\r\n   Z']]);
  measure([[doc.indexOf('wide'),doc.indexOf('final')+5,'merge']]);measure([[0,0,'\r\n'],[doc.length,doc.length,'   😀']]);
 });
 test('measured variable font axes, features and letter spacing',()=>{
  for(const wdth of [75,100]){
   const family='Bahnschrift',size=20,features='"kern" off, "liga" off',variations="'wdth' "+wdth+", 'wght' 620",spacing=1.5;
   const font=fontInfo(family,size,'normal',features,variations,spacing);
   const lines=['AVATAR office ffi fractions 00112233','  Wide WI iii www real geometry','Tabbed\taxes\tline'];
   const w=DOMLineBreaksComputerFactory.create(mainWindow).createLineBreaksComputer({getLineContent:n=>lines[n-1],getLineInjectedText:()=>null},font,4,13,1,'normal',false,false);lines.forEach((_,i)=>w.addRequest(i+1,null));w.finalize();
  }
 });
 test('first model position and pixel delta across reflow',()=>{
  const lines=Array.from({length:42},(_,i)=>'x'.repeat(31+(i%7)));
  for(const scroll of [0,39,357,1049])withTestCodeEditor(lines,{lineHeight:20,wordWrap:'wordWrapColumn',wordWrapColumn:9,wrappingIndent:'none',padding:{top:5,bottom:3}},(e,v)=>{
   v.viewLayout.setScrollPosition({scrollTop:scroll},ScrollType.Immediate);
   const state=v.saveState(),top=v.viewLayout.getCurrentScrollTop(),height=v.viewLayout.getVerticalOffsetForLineNumber(2)-v.viewLayout.getVerticalOffsetForLineNumber(1),padding=v.viewLayout.getVerticalOffsetForLineNumber(1);
   e.updateOptions({wordWrapColumn:14});
   const f=e.getOption(EditorOption.fontInfo);data.restore.push({lines,top,height,padding,state,widths:[f.typicalHalfwidthCharacterWidth,f.typicalFullwidthCharacterWidth,f.fontSize],reduced:v.reduceRestoreState(state)});
  });
 });
 test('rendered control pictures, tabs and logical column mapping',()=>{
  for(const text of ['a\t  b \t c','\x00\x01\x1b\x7fZ','A\u2028\u2029\u0085\ufeffz','abc\u2066def\u2069 \u202eghi\u200f','漢\t😁\tあ','\t\t\t'])for(const controls of [true,false])for(const start of [0,3]){
    const v=globalThis.renderControls(text,controls,start);
    data.controls.push({text,controls,start,...v});
  }
 });
 test('original font, wrapping and accessibility options',()=>{
  for(const raw of [{},{wrappingStrategy:'advanced',wrappingIndent:'indent',fontLigatures:true,fontVariations:true,fontWeight:'650',letterSpacing:1.25,fullwidthCharacterWidth:'twoCells'},
   {wrappingStrategy:'no',accessibilitySupport:'on',wrappingIndent:'deepIndent',fontWeight:'bold',fontVariations:'true',fontLigatures:'false',letterSpacing:50},
   {accessibilitySupport:'off',fontVariations:"'wght' 575, 'wdth' 85",fontLigatures:'"kern" 0',letterSpacing:-10},
   {fontVariations:true,fontWeight:'lighter',fontLigatures:''},{fontVariations:'true',fontWeight:'642px',letterSpacing:'2px'},
   {fontVariations:true,fontWeight:'normal',wrappingStrategy:'simple',wrappingIndent:'same',fullwidthCharacterWidth:'twoCells'}]){
   for(const screen of [false,true])for(const mono of [false,true]){
    const opt=k=>EditorOptions[k==='fontLigatures'?'fontLigatures2':k].validate(raw[k]);
    const env={accessibilitySupport:screen?2:1,fontInfo:{isMonospace:mono}};
    const access=EditorOptions.accessibilitySupport.compute(env,null,opt('accessibilitySupport'));
    const opts={get:id=>id===EditorOption.accessibilitySupport?access:opt('fullwidthCharacterWidth')};
    const font=BareFontInfo._create('Consolas',opt('fontWeight'),14,opt('fontLigatures'),opt('fontVariations'),19,opt('letterSpacing'),1,true);
    data.options.push({raw,screen,mono,strategy:EditorOptions.wrappingStrategy.compute(env,opts,opt('wrappingStrategy')),indent:EditorOptions.wrappingIndent.compute(env,opts,opt('wrappingIndent')),two:EditorOptions.effectiveFullwidthCharacterWidth.compute(env,opts)==='twoCells',features:font.fontFeatureSettings,variations:font.fontVariationSettings,spacing:font.letterSpacing,weight:font.fontWeight});
   }
  }
 });
});`;
async function main(){
 const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-dom-wrap-'));
 try{
 const bundle=path.join(tmp,'suite.js');
 await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'browser',format:'iife',outfile:bundle,loader:{'.css':'empty'},alias:{assert:path.join(deps,'assert/build/assert.js'),sinon:path.join(deps,'sinon/pkg/sinon-esm.js')},nodePaths:[deps],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'browser-process',setup(b){
  b.onLoad({filter:/[\\/]viewLineRenderer\.test\.ts$/},a=>{
   const raw=fs.readFileSync(a.path,'utf8'),cut=raw.indexOf("suite('renderViewLine - useTwoCellFullwidthCharacters'");
   const needle='const actual = renderViewLine(createRenderLineInput({',tail='}));\n\t\treturn inflateRenderLineOutput(actual).html;';
   if(cut<0||!raw.slice(cut).includes(needle)||!raw.slice(cut).includes(tail))throw Error('Unexpected reference renderer suite');
   const code=raw.slice(0,cut)+raw.slice(cut).replace(needle,'const input=createRenderLineInput({').replace(tail,'}); const actual=renderViewLine(input);globalThis.recordCells(input,actual);\n\t\treturn inflateRenderLineOutput(actual).html;');
   return {loader:'ts',resolveDir:path.dirname(a.path),contents:code+"\nglobalThis.renderControls=(lineContent,renderControlCharacters,startVisibleColumn)=>{const input=createRenderLineInput({lineContent,isBasicASCII:strings.isBasicASCII(lineContent),containsRTL:strings.containsRTL(lineContent),lineTokens:createViewLineTokens([createPart(lineContent.length,1)]),renderControlCharacters,startVisibleColumn,tabSize:4,renderWhitespace:'none'});const out=renderViewLine(input),el=document.createElement('div');el.innerHTML=out.html;return {rendered:el.textContent,columns:Array.from({length:lineContent.length+1},(_,i)=>out.characterMapping.getHorizontalOffset(i+1))};};"};
  });
  b.onLoad({filter:/node_modules[\\/](?:assert|util)[\\/].*\.js$/},a=>({contents:'var process=require('+JSON.stringify(path.join(deps,'process/browser.js'))+');\n'+fs.readFileSync(a.path,'utf8'),loader:'js',resolveDir:path.dirname(a.path)}));}}]});
 const css=fs.readFileSync(path.join(root,'src/vs/editor/browser/viewParts/viewLines/viewLines.css'),'utf8');
 const script=fs.readFileSync(bundle,'utf8').replace(/<\/script/gi,'<\\/script');
 const html='<!doctype html><meta charset=utf-8><style>'+css+'</style><pre id="result"></pre><script src="'+pathToFileURL(path.join(deps,'mocha/mocha.js')).href+'"></script><script>window.errors=[];window.onerror=(m,s,l,c,e)=>errors.push(e?.stack||m);mocha.setup({ui:"tdd",reporter:function(r){r.on("fail",(t,e)=>errors.push(t.fullTitle()+" "+e.stack));}});mocha.grep(/DOMLineBreaksComputer|native advanced wrap comparisons|renderViewLine - useTwoCellFullwidthCharacters/);</script><script>'+script+'</script><script>const run=mocha.run(f=>document.getElementById("result").textContent=encodeURIComponent(JSON.stringify({f,errors,data:window.oracle,passed:run.stats.passes})));</script>';
 fs.writeFileSync(path.join(tmp,'index.html'),html);
 const exe=process.env.RSCODE_TEST_BROWSER||[path.join(process.env['ProgramFiles(x86)']||'','Microsoft/Edge/Application/msedge.exe'),path.join(process.env.ProgramFiles||'','Google/Chrome/Application/chrome.exe')].find(p=>fs.existsSync(p));
 const run=spawnSync(exe,['--headless','--disable-gpu','--disable-background-networking','--disable-component-update','--disable-sync','--no-first-run','--no-default-browser-check','--disable-extensions','--user-data-dir='+path.join(tmp,'profile'),'--virtual-time-budget=30000','--dump-dom',pathToFileURL(path.join(tmp,'index.html')).href],{encoding:'utf8',windowsHide:true,timeout:60000,maxBuffer:32*1024*1024});
 const match=run.stdout?.match(/<pre id="result">([^<]+)<\/pre>/);if(!match)throw Error(run.error||'Missing browser results');
 const report=JSON.parse(decodeURIComponent(match[1]));if(report.f||report.errors.length||report.passed!==35)throw Error(report.errors.join('\n')||'Missing original tests');
 fs.writeFileSync(output,JSON.stringify(report.data)+'\n');
 console.log('28 original tests + 7 comparisons passed; '+report.data.cases.length+' wrap samples');
 }finally{fs.rmSync(tmp,{recursive:true,force:true,maxRetries:6,retryDelay:150});}
}
main().catch(e=>{console.error(e);process.exitCode=1});
