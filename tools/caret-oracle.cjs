// Compare native caret edits with the pinned editor actions and their original tests.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const source=String.raw`import {withTestCodeEditor} from './src/vs/editor/test/browser/testCodeEditor.ts';
import {Selection} from './src/vs/editor/common/core/selection.ts';
import {EditorExtensionsRegistry} from './src/vs/editor/browser/editorExtensions.ts';
import './src/vs/editor/contrib/caretOperations/browser/caretOperations.ts';
import './src/vs/editor/contrib/caretOperations/browser/transpose.ts';
require('./src/vs/editor/contrib/caretOperations/test/browser/moveCarretCommand.test.ts');
const cases=[];
const ids=['editor.action.moveCarretLeftAction','editor.action.moveCarretRightAction','editor.action.transposeLetters'];
const actions=[...EditorExtensionsRegistry.getEditorActions()].filter(a=>ids.includes(a.id));
if(actions.length!==3)throw Error('Missing caret actions');
const units=s=>Array.from({length:s.length},(_,i)=>s.charCodeAt(i));
suite('native caret commands',()=>{test('original actions on single and multiple selections',()=>{
  const samples=[
    [['012345'],[[1,3,1,5]]], [['012345'],[[1,5,1,3]]], [['abc'],[[1,1,1,1]]],
    [['abc'],[[1,4,1,4]]], [['a'],[[1,2,1,2]]], [['abc','','def'],[[2,1,2,1]]],
    [['abc','def'],[[1,2,2,2]]], [['abc','de'],[[2,1,2,1]]],
    [['abc','d'],[[2,2,2,2]]], [['',''],[[2,1,2,1]]],
    [['abc','abc'],[[2,2,2,2],[1,1,1,1]]], [['abcdefghijk'],[[1,3,1,5],[1,7,1,9]]],
    [['abcdefghijk'],[[1,3,1,4],[1,5,1,6]]], [['abcdefghijk'],[[1,2,1,2],[1,3,1,3],[1,4,1,4]]],
    [['abc','defgh'],[[1,1,1,3],[2,3,2,3]]], [['abc','defgh'],[[1,2,1,2],[2,2,2,4]]],
    [['a😀界z'],[[1,4,1,5]]], [['a界😀z'],[[1,2,1,3]]], [['a😀界z'],[[1,4,1,4]]],
    [['a'+'́'.repeat(150)+'yz'],[[1,152,1,152]]], [['界'.repeat(130)+'👩‍💻z'],[[1,136,1,136]]],
    [['áb界'],[[1,3,1,3]]], [['🇨🇳👍🏽xy'],[[1,5,1,5]]], [['a👩‍💻z'],[[1,7,1,7]]],
    [['12','😀','end'],[[3,1,3,1],[1,2,1,2]]], [['','x',''],[[1,1,1,1],[2,2,2,2]]],
  ];
  for(const [lines,selections] of samples)for(const eol of ['\n','\r\n'])for(const action of actions){
    withTestCodeEditor(lines,{},editor=>{
      const m=editor.getModel();m.setEOL(eol==='\n'?0:1);editor.setSelections(selections.map(s=>new Selection(...s)));
      const snapshot=()=>({units:units(m.getValue()),cursors:editor.getSelections().map(s=>[m.getOffsetAt(s.getSelectionStart()),m.getOffsetAt(s.getPosition())])});
      const before=snapshot(),changes=[];const listener=m.onDidChangeContent(e=>changes.push(e.changes.map(c=>[c.rangeOffset,c.rangeLength,units(c.text)])));
      action.run(null,editor,undefined);listener.dispose();
      const after=snapshot();let undo,redo;
      if(changes.length){m.undo();undo=snapshot();m.redo();redo=snapshot();}
      cases.push({id:action.id,eol,before,after,changes,undo,redo});
    });
  }
});});
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_CARET_OUT,JSON.stringify(cases)+'\n'));`;
async function main(){
 const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-caret-'));
 try {
  const bundle=path.join(tmp,'suite.cjs');
  await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',outfile:bundle,loader:{'.css':'empty','.ttf':'empty','.svg':'text'},external:['sinon'],nodePaths:[deps],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}}});
  const r=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',bundle],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_CARET_OUT:output}});
  if(r.status!==0)throw Error('Caret command comparisons failed');
 } finally { fs.rmSync(tmp,{recursive:true,force:true}); }
}
main().catch(e=>{console.error(e);process.exitCode=1});


