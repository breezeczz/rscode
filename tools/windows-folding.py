"""Exercise folding configuration, native hit targets and persisted controller state in private windows."""
import json
import pathlib
import tempfile
import time
from windows_fixture import Window

def layout(profile):
    return next((profile/'User'/'workspaceStorage').glob('*/layout.json'))

def editor_view(data, file):
    return next(view for group in data['editors'].values() for name,view in group.items()
                if pathlib.PureWindowsPath(name).name==file.name)

def state(profile,file):
    data=json.loads(layout(profile).read_bytes())
    return editor_view(data,file)['contributionsState']['editor.contrib.folding']

def expect(profile,file,predicate,label):
    end=time.monotonic()+9
    last=None
    while time.monotonic()<end:
        try:
            last=state(profile,file)
            if predicate(last): return last
        except (StopIteration,KeyError,FileNotFoundError,PermissionError,json.JSONDecodeError): pass
        time.sleep(.06)
    raise AssertionError((label,last))

def settings(folder,opts):
    d=folder/'.vscode'
    d.mkdir(exist_ok=True)
    (d/'settings.json').write_text(json.dumps(opts),encoding='utf8')

with tempfile.TemporaryDirectory(prefix='rscode-fold-state-') as temp:
    root=pathlib.Path(temp);folder=root/'project';folder.mkdir()
    profile=root/'profile';file=folder/'fold.json'
    original='[\n'+',\n'.join('{\n"value": '+str(i)+'\n}' for i in range(24))+'\n]\n'
    file.write_bytes(original.encode())
    settings(folder,{'[json]':{'editor.foldingMaximumRegions':10, 'editor.unfoldOnClickAfterEndOfLine':True}})
    with Window(profile,folder,file) as w:
        expect(profile,file,lambda s:s.get('provider')=='syntax','syntax provider')
        w.palette('editor.foldAll')
        saved=expect(profile,file,lambda s:len(s.get('collapsedRegions',[]))==10,'syntax folding limit')
        assert saved['lineCount']==original.count('\n')+1
        assert not saved['foldedImports']
        assert saved['collapsedRegions'][0]['startLineNumber']==1
        w.click(w.left+255,99)
        expect(profile,file,lambda s:len(s.get('collapsedRegions',[]))==9,'unfold by clicking empty space')
    with Window(profile,folder,file) as w:
        reopened=expect(profile,file,lambda s:s.get('provider')=='syntax' and len(s.get('collapsedRegions',[]))==9,'view restoration')
        assert reopened['provider']=='syntax'
        w.palette('editor.unfoldAll')
        expect(profile,file,lambda s:'collapsedRegions' not in s,'explicit unfold')
    # Convert a real persisted snapshot to the previous release's flat list and check automatic migration.
    p=layout(profile);data=json.loads(p.read_bytes());v=editor_view(data,file)
    del v['contributionsState'];v['folded']=saved['collapsedRegions'];p.write_text(json.dumps(data),encoding='utf8')
    with Window(profile,folder,file) as w:
        expect(profile,file,lambda s:s.get('collapsedRegions')==saved['collapsedRegions'],'legacy restoration')
    assert 'folded' not in editor_view(json.loads(p.read_bytes()),file)
    # With folding disabled, reopening hides neither code nor the second physical line.
    settings(folder,{'editor.folding':False})
    with Window(profile,folder,file) as w:
        expect(profile,file,lambda s:s=={},'disabled controller state')
        w.click(w.left+137,119);w.key(0x24);w.key(0x37)
        w.click(53,17);w.click(76,127)
        assert file.read_bytes()==original.replace('[\n{','[\n7{',1).encode()
    # The same non-indented JSON has no indent ranges. A #region marker still works in JSONC.
    file.write_bytes(original.encode())
    settings(folder,{'[json]':{'editor.foldingStrategy':'indentation'}})
    with Window(profile,folder,file) as w:
        expect(profile,file,lambda s:s.get('provider')=='indent','new provider after settings change')
        w.palette('editor.foldAll')
    assert 'collapsedRegions' not in state(profile,file)
    code=folder/'regions.jsonc';code.write_bytes(b'// #region name\none\ntwo\n// #endregion\nend')
    settings(folder,{'editor.foldingStrategy':'indentation'})
    with Window(root/'markers',folder,code) as w:
        w.palette('editor.foldAll')
        expect(root/'markers',code,lambda s:len(s.get('collapsedRegions',[]))==1,'JSONC indent region markers')
        w.click(w.left+255,99)
    assert len(state(root/'markers',code)['collapsedRegions'])==1
    live=root/'live'
    settings_path=folder/'.vscode/settings.json'
    settings_path.write_text('{\n  "editor.folding": true,\n  "editor.foldingStrategy": "auto"\n}',encoding='utf8')
    with Window(live,folder,file) as w:
        w.palette('editor.foldAll')
        expect(live,file,lambda s:bool(s.get('collapsedRegions')),'folds before live change')
        w.palette('workbench.action.openWorkspaceSettingsFile')
        x=w.left+9
        w.click(x,137);w.click(x+25,137+16+26)
        assert json.loads(settings_path.read_bytes())['editor.foldingStrategy']=='indentation'
        w.click(53,17);w.click(76,49+5*26)
        expect(live,file,lambda s:s.get('provider')=='indent','live switch to indent provider')
        w.palette('workbench.action.openWorkspaceSettingsFile')
        w.click(x,118);w.click(x+25,118+16+26)
        assert json.loads(settings_path.read_bytes())['editor.folding'] is False
        w.click(53,17);w.click(76,49+5*26)
        expect(live,file,lambda s:s=={},'disable folding while original tab is inactive')
    settings(folder,{'editor.foldingStrategy':'indentation'})
    pending=root/'pending';pending_code=folder/'shift.rs'
    pending_code.write_bytes(b'// pre\n// #region m\none\ntwo\n// #endregion\nend')
    with Window(pending,folder,pending_code) as w:
        w.palette('editor.foldAll')
        before=expect(pending,pending_code,lambda s:len(s.get('collapsedRegions',[]))==1,'pending initial fold')['collapsedRegions'][0]
        w.click(w.left+108,99);w.key(0x24);w.key(0x0d)
        # Graceful close here captures the moving decorations before the debounce callback is due.
    moved=state(pending,pending_code)['collapsedRegions'][0]
    assert (moved['startLineNumber'],moved['endLineNumber'],moved['checksum'])==(before['startLineNumber']+1,before['endLineNumber']+1,before['checksum'])
    assert pending_code.read_bytes().startswith(b'// pre')
    with Window(pending,folder,pending_code) as w:
        expect(pending,pending_code,lambda s:s.get('provider')=='indent' and s.get('collapsedRegions')==[moved],'restore shifted fold on recovered content')
        w.click(53,17);w.click(76,127)
    assert pending_code.read_bytes().startswith(b'\n// pre')
    print('PASS: live JSONC configuration, pending recompute and hot exit, syntax and indentation providers, region limit and markers, disabled folding, configurable end-of-line clicks, original controller state and legacy restart')
