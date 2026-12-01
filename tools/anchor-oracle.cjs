// The anchor contribution has no standalone upstream test file. Exercise its actual controller
// with the same test editor used by the upstream editing suites.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(s=>path.resolve(s));
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-anchor-'));
const source=`
import {SelectionAnchorController} from './src/vs/editor/contrib/anchorSelect/browser/anchorSelect.ts';
import {withTestCodeEditor} from './src/vs/editor/test/browser/testCodeEditor.ts';
import {MockContextKeyService} from './src/vs/platform/keybinding/test/common/mockKeybindingService.ts';
import {Range} from './src/vs/editor/common/core/range.ts';
const cases=[];
suite('rsCode comparison with SelectionAnchorController',()=>{
 test('anchor follows edits and is cleared after selecting',()=>withTestCodeEditor('one\\ntwo 😀 words',{},editor=>{
 const m=editor.getModel(),a=new SelectionAnchorController(editor,new MockContextKeyService());
 const ops=[['pos',4],['set'],['insert',4,'大'],['pos',0],['goto'],['pos',1],['select'],['set'],['pos',10],['set'],['insert',0,'X\\n'],['pos',5],['goto'],['cancel'],['goto']];
 for(const op of ops){switch(op[0]){case 'pos':editor.setPosition(m.getPositionAt(op[1]));break;case 'set':a.setSelectionAnchor();break;case 'goto':a.goToSelectionAnchor();break;case 'select':a.selectFromAnchorToCursor();break;case 'cancel':a.cancelSelectionAnchor();break;case 'insert':editor.executeEdits('test',[{range:Range.fromPositions(m.getPositionAt(op[1])),text:op[2]}]);break;}
 const sel=editor.getSelection();const d=a.decorationId&&m.getDecorationRange(a.decorationId);
 cases.push({op,text:m.getValue(),selection:[m.getOffsetAt(sel.getSelectionStart()),m.getOffsetAt(sel.getPosition())],anchor:d?m.getOffsetAt(d.getStartPosition()):null});
 }a.dispose();}));
});suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_ANCHOR,JSON.stringify(cases)+'\\n'));
`;
async function main(){await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,format:'cjs',platform:'node',loader:{'.css':'empty'},outfile:path.join(temp,'tests.cjs'),external:['sinon'],nodePaths:[deps],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'anchor-controller',setup(build){build.onLoad({filter:/[\\/]anchorSelect\.ts$/},a=>({contents:fs.readFileSync(a.path,'utf8')+'\nexport {SelectionAnchorController};',loader:'ts',resolveDir:path.dirname(a.path)}));}}]});
 const res=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',path.join(temp,'tests.cjs')],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_ANCHOR:output}});process.exitCode=res.status??1;
}main().catch(e=>{console.error(e);process.exitCode=1});

