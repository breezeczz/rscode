"""Measure private bytes of a quiescent native editor and its own WebView2 subprocesses."""
import json
import os
import pathlib
import subprocess
import time
from windows_fixture import Window,private_workspace

def processes(pid):
    env={**os.environ,'RSCODE_MEASURE_PID':str(pid)}
    command=r"""$rootId=[int]$env:RSCODE_MEASURE_PID
$all=@(Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name)
$ids=@($rootId)
for($i=0;$i -lt $ids.Count;$i++){foreach($p in $all){if($p.ParentProcessId -eq $ids[$i] -and $ids -notcontains $p.ProcessId){$ids+=[int]$p.ProcessId}}}
$result=@(foreach($id in $ids){$p=Get-Process -Id $id -ErrorAction SilentlyContinue;if($p){[pscustomobject]@{name=$p.ProcessName;privateBytes=$p.PrivateMemorySize64}}})
ConvertTo-Json -Compress -InputObject $result"""
    return json.loads(subprocess.check_output(['powershell.exe','-NoProfile','-NonInteractive','-Command',command],env=env,creationflags=subprocess.CREATE_NO_WINDOW))

with private_workspace('rscode-wrap-processes-') as tmp:
    root=pathlib.Path(tmp);project=root/'document';project.mkdir()
    settings=project/'.vscode/settings.json';settings.parent.mkdir()
    source=project/'sample.txt'
    source.write_bytes('\r\n'.join(f'{i:04}   alphaBeta iiii WWWW 中日韩 😀 public class text wrapping' for i in range(1200)).encode())
    report={'lines':1200,'bytes':source.stat().st_size,'font':'Segoe UI','fontSize':16,'columns':18,'strategies':{}}
    for strategy in ['simple','advanced']:
        settings.write_text(json.dumps({'editor.wrappingStrategy':strategy,'editor.wordWrap':'wordWrapColumn',
           'editor.wordWrapColumn':18,'editor.fontSize':16,'editor.fontFamily':'Segoe UI','editor.accessibilitySupport':'off'}),encoding='utf8')
        profile=root/strategy
        with Window(profile,project,source) as w:
            deadline=time.monotonic()+30
            while True:
                try:
                    data=json.loads(next(profile.glob('User/workspaceStorage/*/layout.json')).read_bytes())
                    if any('firstPosition' in v for group in data['editors'].values() for v in group.values()):break
                except (StopIteration,OSError,KeyError,ValueError):pass
                if time.monotonic()>deadline:raise AssertionError('First viewport did not settle')
                time.sleep(.12)
            time.sleep(.75)
            rows=processes(w.proc.pid)
            assert any(r['name']=='rscode' for r in rows)
            children=[r for r in rows if r['name'].lower()=='msedgewebview2']
            assert bool(children)==(strategy=='advanced'),rows
            report['strategies'][strategy]={'mainPrivateBytes':next(r['privateBytes'] for r in rows if r['name']=='rscode'),
                'webviewProcesses':len(children),'webviewPrivateBytes':sum(r['privateBytes'] for r in children),
                'treePrivateBytes':sum(r['privateBytes'] for r in rows)}
    out=pathlib.Path(__file__).resolve().parents[1]/'target/bench-results/advanced-wrap-processes.json'
    out.parent.mkdir(parents=True,exist_ok=True);out.write_text(json.dumps(report,indent=2)+'\n',encoding='utf8')
    print(json.dumps(report['strategies']))
