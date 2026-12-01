// Build the reference harness beside the pinned Code - OSS sources and run their Mocha tests.
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const {spawnSync} = require('node:child_process');
const [root, deps, output] = process.argv.slice(2).map(p => path.resolve(p));

async function main() {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'rscode-delete-'));
  try {
    const bundle = path.join(tmp, 'suite.cjs');
    const configs = ['rust', 'json'].map(name =>
      fs.readFileSync(path.join(root, 'extensions', name, 'language-configuration.json'), 'utf8'));
    const contents = fs.readFileSync(path.join(__dirname, 'delete-reference.ts'), 'utf8')
      .replace('UPSTREAM_CONFIGS', () => JSON.stringify(configs));
    await require(path.join(deps, 'esbuild')).build({
      stdin: {contents, resolveDir: root, loader: 'ts'},
      bundle: true, platform: 'node', format: 'cjs', outfile: bundle, nodePaths: [deps],
      loader: {'.css':'empty','.ttf':'empty','.svg':'text'}, external: ['sinon'], logLevel: 'error',
      tsconfigRaw: {compilerOptions: {experimentalDecorators: true, useDefineForClassFields: false}}
    });
    const match = [
      'Test atomicPosition', 'Test whitespaceVisibleColumn', 'issue #115221', 'issue #99629',
      'Backspace removes whitespaces', 'issue #1140:', 'issue #112301:', 'issue #123178:',
      'autoClosingPairs -', 'issue #118270', 'issue #37315', 'issue #6841:', 'issue #25658',
      'issue #72177', 'issue #55314', 'issue #61070', 'issue #132912', 'issue #85983',
      'there is an undo stop between', 'issue #26820:', 'issue #144690:', 'issue #82701:', 'rsCode deletion and character pairs'
    ].join('|');
    const result = spawnSync(process.execPath, [path.join(deps, 'mocha/bin/mocha.js'),
      '--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot','--grep',match,bundle],
      {stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_DELETE_FIXTURE:output}});
    if (result.status !== 0) throw Error('Upstream deletion comparisons failed');
  } finally {
    fs.rmSync(tmp,{recursive:true,force:true});
  }
}
main().catch(error => {console.error(error);process.exitCode=1;});

