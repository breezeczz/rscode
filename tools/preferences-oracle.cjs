// Record original configuration resolution, settings widgets and FoldingController mouse operations.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(s=>path.resolve(s));
const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-editor-options-'));
const source=`
import {createTextModel} from './src/vs/editor/test/common/testTextModel.ts';
import {SettingsEditorModel} from './src/vs/workbench/services/preferences/common/preferencesModels.ts';
import {EditSettingRenderer} from './src/vs/workbench/contrib/preferences/browser/preferencesRenderers.ts';
import {EditPreferenceWidget} from './src/vs/workbench/contrib/preferences/browser/preferencesWidgets.ts';
import {ConfigurationModelParser} from './src/vs/platform/configuration/common/configurationModels.ts';
import {NullLogService} from './src/vs/platform/log/common/log.ts';
import {ColorThemeData} from './src/vs/workbench/services/themes/common/colorThemeData.ts';
import {FoldingModel} from './src/vs/editor/contrib/folding/browser/foldingModel.ts';
import {FoldingController} from './src/vs/editor/contrib/folding/browser/folding.ts';
import {FoldingRegions} from './src/vs/editor/contrib/folding/browser/foldingRanges.ts';
import {FoldingDecorationProvider} from './src/vs/editor/contrib/folding/browser/foldingDecorations.ts';
import {Range} from './src/vs/editor/common/core/range.ts';
import {MouseTargetType} from './src/vs/editor/browser/editorBrowser.ts';
import {EditorOptions} from './src/vs/editor/common/config/editorOptions.ts';
import {MonospaceLineBreaksComputerFactory} from './src/vs/editor/common/viewModel/monospaceLineBreaksComputer.ts';
const result={settings:[],entries:[],foldMouse:[],tokenColors:[],wrapSettings:[]};
suite('rsCode settings and folding contributions',()=>{
 test('general and theme-specific token customizations',()=>{
 const name='2026 Dark',t=ColorThemeData.createLoadedEmptyTheme('vs-dark',name);
 const before={comments:'#010203','[2026 Dark]':{comments:{lineHeight:2},textMateRules:[{scope:'meta',settings:{fontFamily:'Arial'}}]}};
 const after={keywords:{lineHeight:1.5},'[dark]':{numbers:'#fff'},'[2026*][*Dark]':{textMateRules:[{scope:'comment.line',settings:{fontSize:1.3}}]},'[*26 Da*]':{strings:'#a78'}};
 const resolve=o=>{const p=new ConfigurationModelParser('settings',new NullLogService());p.parse(JSON.stringify({'editor.tokenColorCustomizations':o}));return p.configurationModel;};
 for(const [u,w] of [[before,after],[after,before],[{},{}],[{comments:{lineHeight:2}},{comments:{foreground:'#812'}}]]){
 t.setCustomTokenColors(resolve(u).merge(resolve(w)).getValue('editor.tokenColorCustomizations'));
 result.tokenColors.push({u,w,name,rules:structuredClone(t.customTokenColors)});
 }
 });
 test('language and scope resolution followed by editor option validation',()=>{
 const resolve=s=>{const p=new ConfigurationModelParser('settings',new NullLogService());p.parse(s);return p.configurationModel};
 const user='{"editor.glyphMargin":false, "editor.lineNumbersMinChars":99, "[rust]":{"editor.lineNumbers":"relative"}, "[rust][json]":{"editor.wordWrapIndicator":true},}';
 const workspace='{/* local */"editor.glyphMargin":true,"editor.showFoldingControls":"always","editor.wordWrap":"bounded","editor.wordWrapColumn":58,"[json]":{"editor.lineDecorationsWidth":"1.75ch","editor.glyphMargin":false}, "[rust][json]":{"editor.wordWrap":"on"}}';
 for(const [u,w,lang] of [[user,workspace,'rust'],[user,workspace,'json'],[user,workspace,'plaintext'],['{"[rust][z]":{"editor.wordWrap":"bounded"},"[rust][a]":{"editor.wordWrap":"on"}}','{}','rust'],['{"[rust][z]":{"editor.wordWrap":"bounded"},"[rust]":{"editor.wordWrap":"wordWrapColumn"}}','{"[rust][z]":{"editor.wordWrap":"on"}}','rust'],['{}','{}','rust'],['{"editor.wordWrapColumn":"112x","editor.glyphMargin":"false","editor.lineNumbersMinChars":999}', '{}','json']]){
   const cfg=resolve(u).merge(resolve(w)).override(lang).getValue('editor')||{};
   const check=k=>EditorOptions[k].validate(cfg[k]); const width=EditorOptions.lineDecorationsWidth.compute({fontInfo:{typicalHalfwidthCharacterWidth:8.25}},null,check('lineDecorationsWidth'));
   result.settings.push({u,w,lang,out:[check('glyphMargin'),check('foldingHighlight'),check('wordWrapIndicator'),check('lineNumbersMinChars'),width,check('showFoldingControls'),check('wordWrap'),check('wordWrapColumn'),check('lineNumbers').renderType]});
 }
 });
 test('configured wrapping on first layout, text edits and a narrower viewport',()=>{
 const edit=' @界';
 const text=['    alpha@delta.bravo!more text','ab 字漢語中日韩 followed by words','    "alpha\\\\nbeta" and "x\\\\ny"','#abc@def@ghi#end','', '    alpha@delta.bravo!more text'];
 const configs=[{}, {'editor.wrappingIndent':'none'}, {'editor.wrappingIndent':'deepIndent'}, {'editor.wordBreak':'keepAll'},
 {'editor.wrapOnEscapedLineFeeds':true}, {'editor.wordWrapBreakBeforeCharacters':'#','editor.wordWrapBreakAfterCharacters':'@'},
 {'editor.wordWrapBreakBeforeCharacters':'','editor.wordWrapBreakAfterCharacters':'','editor.wrappingIndent':'indent'},
 {'editor.wrappingIndent':'invalid','editor.wrapOnEscapedLineFeeds':'false','editor.wordWrapBreakBeforeCharacters':false},
 {'editor.wordBreak':'keepAll','[rust]':{'editor.wrappingIndent':'deepIndent','editor.wrapOnEscapedLineFeeds':true,'editor.wordWrapBreakAfterCharacters':'@'}}];
 for(const cfg of configs){
  const parser=new ConfigurationModelParser('settings',new NullLogService());parser.parse(JSON.stringify(cfg));
  const raw=parser.configurationModel.override('rust').getValue('editor')||{};
  const get=k=>EditorOptions[k].validate(raw[k]);
  const factory=new MonospaceLineBreaksComputerFactory(get('wordWrapBreakBeforeCharacters'),get('wordWrapBreakAfterCharacters'));
  const lines=text.slice(),snapshots=[];let previous=[];
  for(const [width,changed] of [[15,false],[15,true],[12,false]]){
   if(changed)lines[0]=edit+lines[0];
   const worker=factory.createLineBreaksComputer({getLineContent:n=>lines[n-1],getLineInjectedText:()=>null},{typicalHalfwidthCharacterWidth:7,typicalFullwidthCharacterWidth:14,fontSize:14},4,width,get('wrappingIndent'),get('wordBreak'),get('wrapOnEscapedLineFeeds'),false);
   lines.forEach((_,i)=>worker.addRequest(i+1,changed&&i===0?null:previous[i]||null));
   previous=worker.finalize();snapshots.push(previous.map(p=>p?{breaks:p.breakOffsets.slice(),columns:p.breakOffsetsVisibleColumn.slice(),indent:p.wrappedTextIndentLength}:null));
  }
  result.wrapSettings.push({cfg,text,edit,snapshots});
 }
 });
 test('editable setting ranges, action labels, decoration and change of value',()=>{
 for(const text of ['{\\r\\n  // 😀 keep comments and stray commas ,}\\r\\n  "editor.glyphMargin": false,\\r\\n  "[rust]": { "editor.wordWrap": "bounded", "editor.lineNumbers":"on", },\\r\\n  "editor.lineNumbersMinChars": 5,\\r\\n}', '{"editor.showFoldingControls":\\n"mouseover", "editor.wordWrapIndicator": true, "editor.foldingHighlight":false}', '{"editor.wrappingIndent":"indent","editor.wordBreak":"keepAll","editor.wrapOnEscapedLineFeeds":true}', '{"ignored":{"editor.wordWrap":"on"}, "a":"/* not a comment */", "[json]":{"editor.lineNumbers":"interval"}}']){
 const m=createTextModel(text),prefs=new SettingsEditorModel({object:{textEditorModel:m},dispose(){}},5);
 const keys=['glyphMargin','foldingHighlight','wordWrapIndicator','lineNumbers','showFoldingControls','wordWrap','wrappingIndent','wordBreak','wrapOnEscapedLineFeeds'];
 const entries=[],data=[];
 for(const grp of prefs.settingsGroups)for(const sec of grp.sections)for(const parent of sec.settings)for(const p of parent.overrides?.length?parent.overrides:[parent]){
   const k=keys.find(k=>'editor.'+k===p.key);if(!k)continue;
   const actions=EditSettingRenderer.prototype.getActions.call({},p,EditorOptions[k].schema['editor.'+k]??EditorOptions[k].schema);
   entries.push({key:p.key,keyLine:p.keyRange.startLineNumber,line:p.valueRange.startLineNumber,endLine:p.valueRange.endLineNumber,range:[m.getOffsetAt(Range.lift(p.valueRange).getStartPosition()),m.getOffsetAt(Range.lift(p.valueRange).getEndPosition())],labels:actions.map(a=>a.label)});
 }
 const widget=new EditPreferenceWidget({createDecorationsCollection:()=>({set:ds=>data.push(...ds),clear(){}}),onMouseDown:()=>({dispose(){}})});
 for(const e of entries)widget.show(e.line,'Edit',[e]);widget.dispose();
 result.entries.push({text,entries,marks:data.map(d=>[d.range.startLineNumber,d.options.glyphMarginClassName,d.options.stickiness])});prefs.dispose();m.dispose();
 }
 });
 test('nested and surrounding folding controls on mouse up',()=>{
 const regions=[[1,9],[2,6],[3,5],[7,8],[11,17],[12,14],[19,22]];
 const m=createTextModel(Array.from({length:23},(_,i)=>'line '+i).join('\\n')),f=new FoldingDecorationProvider({changeDecorations:cb=>m.changeDecorations(cb),removeDecorations:ids=>m.deltaDecorations(ids,[])});
 const fm=new FoldingModel(m,f);fm.update(new FoldingRegions(Uint32Array.from(regions,x=>x[0]),Uint32Array.from(regions,x=>x[1])));
 const controller=Object.create(FoldingController.prototype);Object.assign(controller,{foldingModel:fm,reveal(){}});
 for(const [line,shift,middle,alt] of [[1,true,false,false],[1,true,false,false],[1,false,true,false],[2,false,false,true],[2,false,false,true],[3,false,false,false],[1,true,false,false],[1,true,false,false],[1,false,true,false]]){
 const before=regions.map((_,i)=>fm.regions.isCollapsed(i));controller.mouseDownInfo={lineNumber:line,iconClicked:true};
 controller.onEditorMouseUp({event:{shiftKey:shift,middleButton:middle,altKey:alt},target:{type:MouseTargetType.GUTTER_LINE_DECORATIONS,range:new Range(line,1,line,1)}});
 result.foldMouse.push({regions,before,line,recursive:shift||middle,surrounding:alt,after:regions.map((_,i)=>fm.regions.isCollapsed(i))});
 }
 fm.dispose();m.dispose();
 });
});suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_PREFS,JSON.stringify(result)+'\\n'));`;
async function main(){
 const bundle=path.join(tmp,'tests.cjs');
 await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',outfile:bundle,loader:{'.css':'empty','.ttf':'empty','.svg':'text'},external:['sinon'],nodePaths:[deps],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'observe-setting-actions',setup(b){b.onLoad({filter:/[\\/]preferencesRenderers\.ts$/},a=>({contents:fs.readFileSync(a.path,'utf8')+'\nexport {EditSettingRenderer};',loader:'ts',resolveDir:path.dirname(a.path)}));}}]});
 const r=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',bundle],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_PREFS:output}});
 if(r.status!==0)throw Error('Settings and folding comparison failed');
 fs.unlinkSync(bundle);fs.rmdirSync(tmp);
}
main().catch(e=>{console.error(e);process.exitCode=1;});
