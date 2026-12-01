// Inventory the commands registered by the pinned editor and local-workbench entry points.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output,nativeExe]=process.argv.slice(2).map(p=>path.resolve(p));
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-command-inventory-'));
const entries=[
 'src/vs/editor/editor.all.ts','src/vs/workbench/browser/parts/editor/editor.contribution.ts',
 'src/vs/workbench/contrib/files/browser/fileActions.contribution.ts','src/vs/workbench/contrib/files/browser/files.contribution.ts',
 'src/vs/workbench/contrib/search/browser/search.contribution.ts','src/vs/workbench/contrib/output/browser/output.contribution.ts',
 'src/vs/workbench/browser/actions/layoutActions.ts'
];
const source=`
Error.stackTraceLimit=60;
const registrations=new Map();
globalThis.observeCommand=(id)=>{
 const frames=new Error().stack.split('\\n').map(s=>s.replaceAll('\\\\','/')).map(s=>s.match(/(src\\/vs\\/[^():]+?\\.ts):\\d+:\\d+/)?.[1]).filter(Boolean);
 const origin=frames.find(p=>!['registry/common/platform.ts','platform/actions/common/actions.ts','platform/commands/common/commands.ts','editor/browser/editorExtensions.ts','platform/keybinding/common/keybindingsRegistry.ts','base/common/event.ts'].some(s=>p.endsWith(s)));
 if(origin)registrations.set(id,origin);
};
const registry=require('./src/vs/platform/commands/common/commands.ts').CommandsRegistry;
${entries.map(p=>'require('+JSON.stringify('./'+p)+');').join('\n')}
const rows=[...registry.getCommands().keys()].sort().map(id=>({id,source:registrations.get(id)??null}));
require('node:fs').writeFileSync(process.env.RSCODE_INVENTORY,JSON.stringify({entrypoints:${JSON.stringify(entries)},commands:rows},null,2)+'\\n');
console.log(rows.length+' registered commands');
`;
async function main(){
 await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',packages:'external',sourcemap:true,loader:{'.css':'empty','.svg':'text','.ttf':'empty','.woff':'empty'},outfile:path.join(temp,'inventory.cjs'),logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'observe-registration',setup(build){build.onLoad({filter:/platform[\\/]commands[\\/]common[\\/]commands\.ts$/},args=>{
 const s=fs.readFileSync(args.path,'utf8');const sig='registerCommand(idOrCommand: string | ICommand, handler?: ICommandHandler): IDisposable {';
 if(!s.includes(sig))throw Error('Unknown command registry');return{contents:s.replace(sig,sig+"if(typeof idOrCommand!=='string')globalThis.observeCommand?.(idOrCommand.id);"),loader:'ts',resolveDir:path.dirname(args.path)};
 });}}]});
 const res=spawnSync(process.execPath,['--enable-source-maps','--require',path.join(__dirname,'test-dom.cjs'),path.join(temp,'inventory.cjs')],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_INVENTORY:output}});process.exitCode=res.status??1;
 if(res.status===0&&nativeExe){const r=spawnSync(nativeExe,['--list-commands'],{encoding:'utf8'});if(r.status!==0)throw Error('Native command export failed');const ids=new Set(JSON.parse(r.stdout));const inventory=JSON.parse(fs.readFileSync(output,'utf8'));inventory.commit='661626d0e72f97806550790a98fb87116c9db825';for(const item of inventory.commands)item.registeredInRsCode=ids.has(item.id);const reference=new Set(inventory.commands.map(c=>c.id));inventory.nativeOutsideEntrypoints=[...ids].filter(id=>!reference.has(id));fs.writeFileSync(output,JSON.stringify(inventory,null,2)+'\n');}
}
main().catch(e=>{console.error(e);process.exitCode=1});

