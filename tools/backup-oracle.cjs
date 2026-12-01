// Run the pinned working-copy backup service tests on disk; capture additional identifiers and exact backup bytes.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-backups-'));
const source=`
import {URI} from './src/vs/base/common/uri.ts';
import {VSBuffer,bufferToReadable,streamToBuffer} from './src/vs/base/common/buffer.ts';
import {CancellationToken} from './src/vs/base/common/cancellation.ts';
import {FileService} from './src/vs/platform/files/common/fileService.ts';
import {InMemoryFileSystemProvider} from './src/vs/platform/files/common/inMemoryFilesystemProvider.ts';
import {NullLogService} from './src/vs/platform/log/common/log.ts';
import {WorkingCopyBackupService,WorkingCopyBackupsModel,hashIdentifier} from './src/vs/workbench/services/workingCopy/common/workingCopyBackupService.ts';
import {WorkingCopyBackupTracker} from './src/vs/workbench/services/workingCopy/common/workingCopyBackupTracker.ts';
import {NativeWorkingCopyBackupTracker} from './src/vs/workbench/services/workingCopy/electron-browser/workingCopyBackupTracker.ts';
import {UntitledTextEditorInputSerializer} from './src/vs/workbench/services/untitled/common/untitledTextEditorHandler.ts';
import {ShutdownReason} from './src/vs/workbench/services/lifecycle/common/lifecycle.ts';
import {getSingleFolderWorkspaceIdentifier} from './src/vs/platform/workspaces/node/workspaces.ts';
import {CommandsRegistry} from './src/vs/platform/commands/common/commands.ts';
import {EditorService} from './src/vs/workbench/services/editor/browser/editorService.ts';
import {IEditorService} from './src/vs/workbench/services/editor/common/editorService.ts';
import {IEditorGroupsService} from './src/vs/workbench/services/editor/common/editorGroupsService.ts';
import {IListService} from './src/vs/platform/list/browser/listService.ts';
import './src/vs/workbench/contrib/files/browser/fileCommands.ts';
const data={ids:[],backups:[],delays:[],shutdown:[],untitled:[],models:[],workspaceIds:[],saves:[]};
let modelSuite=false;setup(function(){modelSuite=this.currentTest.fullTitle().includes('WorkingCopyBackupsModel')});teardown(()=>{modelSuite=false});
const traces=new WeakMap();
for(const name of ['add','update','has','get','count','remove','clear']){
 const original=WorkingCopyBackupsModel.prototype[name];WorkingCopyBackupsModel.prototype[name]=function(...args){
 const value=original.apply(this,args);if(!modelSuite)return value;
 let trace=traces.get(this);if(!trace){trace={calls:[],resources:new Map()};traces.set(this,trace);data.models.push(trace.calls);}
 const alias=u=>{const key=u.toString();if(!trace.resources.has(key))trace.resources.set(key,trace.resources.size+1);return trace.resources.get(key)};
 const input=args.length?[alias(args[0]),...args.slice(1)]:[];trace.calls.push([name,structuredClone(input),name==='get'?value.map(alias):(value??null)]);return value;
 };
}
require('./src/vs/workbench/services/workingCopy/test/node/workingCopyBackupService.test.ts');
require('./src/vs/workbench/services/workingCopy/test/electron-browser/workingCopyBackupService.test.ts');
require('./src/vs/workbench/services/workingCopy/test/browser/workingCopyBackupTracker.test.ts');
require('./src/vs/workbench/services/workingCopy/test/electron-browser/workingCopyBackupTracker.test.ts');
suite('rsCode working copy comparisons',()=>{
 test('identifiers, preambles and content bytes',async()=>{
 const log=new NullLogService(),files=new FileService(log),provider=new InMemoryFileSystemProvider(),registration=files.registerProvider('mem',provider);
 const svc=new WorkingCopyBackupService(URI.from({scheme:'mem',path:'/backups'}),files,log);
 try {
 for(const uri of [URI.file('C:\\\\folder name\\\\A #1%?.rs'),URI.file('D:\\\\研究\\\\😀.json'),URI.file('\\\\\\\\SERVER\\\\share name\\\\test.rs'),URI.parse('untitled:Untitled-7'),URI.from({scheme:'custom',authority:'HOST',path:'/x.y/a',query:'q=x y',fragment:'a#b'}),URI.parse('mem:')]){
 for(const typeId of ['', 'custom Type 😀']){
 const id={resource:uri,typeId},hash=hashIdentifier(id);
 data.ids.push({scheme:uri.scheme,authority:uri.authority,path:uri.path,query:uri.query,fragment:uri.fragment,typeId,uri:uri.toString(),hash});
 }}
 const id={resource:URI.file('C:\\\\folder name\\\\中 #读%.rs'),typeId:''};
 for(const [version,body,meta] of [[1,'中文😀\\r\\n',undefined],[2,'', {mtime:9,ctime:1,size:7,etag:'-67',orphaned:false}],[3,'last\\nline',{large:'x'.repeat(10000)}]]){
 await svc.backup(id,bufferToReadable(VSBuffer.fromString(body)),version,meta,CancellationToken.None);
 const file=await files.readFile(svc.toBackupResource(id));const res=await svc.resolve(id);
 data.backups.push({uri:id.resource.toString(),version,body,meta,bytes:file.value.toString(),restored:(await streamToBuffer(res.value)).toString(),restoredMeta:res.meta??null});
 }
 }finally{svc.dispose();registration.dispose();provider.dispose();files.dispose();}
 });
 test('workspace identifiers and save command selection',async()=>{
 for(const path of ['C:/projects/sample','D:/项目/😀','//server/share/code'])for(const salt of [0,1700000000123]){
  const uri=URI.file(path);const workspace=getSingleFolderWorkspaceIdentifier(uri,{birthtimeMs:salt,birthtime:new Date(salt),ino:salt});
  data.workspaceIds.push({resource:{scheme:uri.scheme,path:uri.path,authority:uri.authority},salt,id:workspace.id});
 }
 const editors=Array.from({length:5},(_,i)=>({n:i,isDirty:()=>i!==1&&i!==4,isModified:()=>i!==1&&i!==4,hasCapability:c=>c===4&&(i===2||i===4),matches:e=>e.n===i}));
 const groups=[[3,0,4],[2,1,0]].map((order,i)=>({id:i+1,order,getEditors:()=>order.map(n=>editors[n]),getEditorByIndex:n=>editors[order[n]],getIndexOfEditor:e=>order.indexOf(e.n),isSelected:index=>index===0,get activeEditor(){return editors[order[0]]},get selectedEditors(){return [this.activeEditor]}}));
 const groupService={getGroups:()=>groups,activeGroup:groups[0],getGroup:id=>groups.find(g=>g.id===id)};
 for(const cmd of ['saveAll','workbench.files.action.saveAllInGroup','workbench.action.files.saveFiles']){
  let received;
  const svc={save:async es=>{received=EditorService.prototype.getUniqueEditors.call(svc,es).map(({editor})=>editor.n);return {success:true,editors:[]}},
    editorGroupsContainer:groupService,getAllModifiedEditors:EditorService.prototype.getAllModifiedEditors,saveAll:EditorService.prototype.saveAll};
  const accessor={get:key=>key===IEditorService?svc:key===IEditorGroupsService?groupService:key===IListService?{lastFocusedList:undefined}:{}};
  await CommandsRegistry.getCommand(cmd).handler(accessor,undefined,{groupId:1,editorIndex:0});
  data.saves.push({cmd,groups:groups.map(g=>g.order),out:received});
 }
 });
 test('shutdown choices',async()=>{
 for(const mode of ['off','onExit','onExitAndWindowClose'])for(const folder of [false,true])for(const windows of [1,2])for(const reason of ['CLOSE','QUIT','RELOAD','LOAD']){
 const tracker={filesConfigurationService:{isHotExitEnabled:mode!=='off',hotExitConfiguration:mode},environmentService:{isExtensionDevelopment:false},nativeHostService:{getWindowCount:async()=>windows},contextService:{getWorkbenchState:()=>folder?2:1}};
 const copies=[{capabilities:0},{capabilities:2},{capabilities:4}];const selected=await NativeWorkingCopyBackupTracker.prototype.shouldBackupBeforeShutdown.call(tracker,ShutdownReason[reason]??({CLOSE:1,QUIT:2,RELOAD:3,LOAD:4})[reason],copies);
 data.shutdown.push({mode,folder,windows,reason,out:selected.map(c=>c.capabilities)});
 }});
 test('scheduling and untitled identity',()=>{
 const proto=WorkingCopyBackupTracker.prototype;
 for(const untitled of [false,true])for(const auto of [false,true])for(const delay of [undefined,23]){
 const value=proto.getBackupScheduleDelay.call({filesConfigurationService:{hasShortAutoSaveDelay:()=>auto}},{capabilities:untitled?2:0,backupDelay:delay});
 data.delays.push({untitled,auto,delay,value});
 }
 const serializer=new UntitledTextEditorInputSerializer({isHotExitEnabled:true},{},{});
 for(const [lang,explicit] of [['plaintext',false],['plaintext',true],['rust',false]]){
 const input={resource:URI.parse('untitled:Untitled-7'),isDisposed:()=>false,hasAssociatedFilePath:false,getLanguageId:()=>lang,hasLanguageSetExplicitly:explicit,getEncoding:()=>'utf8'};
 data.untitled.push({lang,explicit,serialized:JSON.parse(serializer.serialize(input))});
 }
 });
});suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_BACKUPS,JSON.stringify(data)+'\\n'));
`;
async function main(){
 const bundle=path.join(tmp,'tests.cjs');
 await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',outfile:bundle,nodePaths:[deps],packages:'external',loader:{'.css':'empty','.svg':'text'},logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}}});
 const r=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot','--timeout','25000',bundle],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_BACKUPS:output}});
 if(r.status!==0)throw Error('Backup comparisons failed');fs.unlinkSync(bundle);fs.rmdirSync(tmp);
}
main().catch(e=>{console.error(e);process.exitCode=1;});
