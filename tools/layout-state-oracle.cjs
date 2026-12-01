const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,dependencies,output]=process.argv.slice(2).map(s=>path.resolve(s));
const esbuild=require(path.join(dependencies,'esbuild'));
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-layout-state-'));
const source=`
import {SerializableGrid} from './src/vs/base/browser/ui/grid/grid.ts';
const cases=[];let name='';setup(function(){name=this.currentTest.fullTitle()});
const serialize=SerializableGrid.prototype.serialize;
const deserial=SerializableGrid.deserialize;
SerializableGrid.prototype.serialize=function(){const grid=serialize.call(this);cases.push({name,grid});return grid;};
SerializableGrid.deserialize=function(grid,...args){
 const result=deserial.call(this,grid,...args);
 const layout=result.layout;
 result.layout=function(width,height,...rest){
 const ret=layout.call(this,width,height,...rest);
 cases.push({name,grid,width,height,restored:serialize.call(this)});return ret;};
 return result;
};
require('./src/vs/base/test/browser/ui/grid/grid.test.ts');
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_GRID_FIXTURE,JSON.stringify(cases)+'\\n'));
`;
esbuild.buildSync({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',loader:{'.css':'empty'},outfile:path.join(temp,'grid.cjs'),nodePaths:[dependencies],external:['sinon'],tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}}});
const res=spawnSync(process.execPath,[path.join(dependencies,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--grep','SerializableGrid','--reporter','dot',path.join(temp,'grid.cjs')],{stdio:'inherit',env:{...process.env,NODE_PATH:dependencies,RSCODE_GRID_FIXTURE:output}});process.exitCode=res.status??1;

