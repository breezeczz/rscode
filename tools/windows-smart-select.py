"""Exercise the menu, alias, controller reset and JSON provider in a private native window."""
import json
import pathlib
import tempfile
import time
from windows_fixture import Window

def selection(w,forward):
    w.click(140,17);w.click(163,49+26*(1 if forward else 2))

def check(profile,name,start,end):
    check_all(profile,name,[(start,end)])

def check_all(profile,name,expected):
    deadline=time.monotonic()+8
    observed=None
    while time.monotonic()<deadline:
        try:
            f=next(profile.glob('User/workspaceStorage/*/layout.json'))
            data=json.loads(f.read_bytes())
            active=str(data['editorpart.state']['activeGroup'])
            v=next(v for p,v in data['editors'][active].items() if pathlib.PureWindowsPath(p).name==name)
            observed=[tuple((s[k]['line'],s[k]['column']) for k in ('anchor','active')) for s in v['selections']]
            if observed==expected:return
        except (StopIteration,KeyError,OSError,json.JSONDecodeError):pass
        time.sleep(.065)
    raise AssertionError((name,expected,observed))

with tempfile.TemporaryDirectory(prefix='rscode-smart-select-') as temp:
    root=pathlib.Path(temp);folder=root/'project';folder.mkdir();profile=root/'profile'
    code=folder/'sample.rs';code.write_bytes(b'let alphaBeta = (value);\r\n')
    with Window(profile,folder,code) as w:
        w.key(0x24)
        for _ in range(6):w.key(0x27)
        selection(w,True);check(profile,code.name,(1,5),(1,10))
        w.palette('editor.action.smartSelect.grow');check(profile,code.name,(1,5),(1,14))
        selection(w,False);check(profile,code.name,(1,5),(1,10))
        w.key(0x37);w.click(53,17);w.click(76,127)
        assert code.read_bytes()==b'let 7Beta = (value);\r\n'
        w.key(0x23);w.key(0x25);selection(w,False)
        check(profile,code.name,(1,20),(1,20))
    file=folder/'data.jsonc'
    file.write_bytes(b'{\r\n  "fooBar": [12, 34],\r\n  "k": 0\r\n}')
    cfg=folder/'.vscode';cfg.mkdir()
    (cfg/'settings.json').write_text(json.dumps({'[jsonc]':{'editor.smartSelect.selectSubwords':False}}),encoding='utf8')
    with Window(root/'json-profile',folder,file) as w:
        w.key(0x28);w.key(0x24)
        # Home on an indented line goes to the first non-whitespace column.
        for _ in range(3):w.key(0x27)
        selection(w,True);check(root/'json-profile',file.name,(2,4),(2,10))
        selection(w,True);check(root/'json-profile',file.name,(2,3),(2,11))
        selection(w,True);check(root/'json-profile',file.name,(2,3),(2,21))
        selection(w,True);check(root/'json-profile',file.name,(2,3),(2,22))
        selection(w,False);w.key(0x38);w.click(53,17);w.click(76,127)
        assert file.read_bytes()==b'{\r\n  8,\r\n  "k": 0\r\n}'
    multi=folder/'multi.txt';multi.write_bytes(b'fooBar + fooBar')
    multi_profile=root/'multi-profile'
    with Window(multi_profile,folder,multi) as w:
        w.key(0x27);selection(w,True);check(multi_profile,multi.name,(1,1),(1,4))
        w.click(140,17);w.click(163,49+6*26)
        initial=[((1,1),(1,4)),((1,10),(1,13))]
        words=[((1,1),(1,7)),((1,10),(1,16))]
        check_all(multi_profile,multi.name,initial)
        selection(w,True);check_all(multi_profile,multi.name,words)
        selection(w,True);check(multi_profile,multi.name,(1,1),(1,16))
        selection(w,False);check_all(multi_profile,multi.name,words)
        selection(w,False);check_all(multi_profile,multi.name,initial)
        w.key(0x37);w.click(53,17);w.click(76,127)
        assert multi.read_bytes()==b'7Bar + 7Bar'
    split=folder/'split.txt';split.write_bytes(b'alphaBeta')
    split_profile=root/'split-profile'
    with Window(split_profile,folder,split) as w:
        w.key(0x27);w.key(0x27)
        selection(w,True);check(split_profile,split.name,(1,1),(1,6))
        w.palette('workbench.action.splitEditor')
        selection(w,False);check(split_profile,split.name,(1,1),(1,6))
        selection(w,True);check(split_profile,split.name,(1,1),(1,10))
        w.click(w.left+35,50)
        selection(w,False);check(split_profile,split.name,(1,3),(1,3))
        w.click((w.left+w.width)/2+35,50)
        selection(w,False);check(split_profile,split.name,(1,1),(1,6))
        w.key(0x37);w.click(53,17);w.click(76,127)
        assert split.read_bytes()==b'7Beta'
    malformed=folder/'unfinished.json';malformed.write_bytes('{ 😀token: true }'.encode())
    invalid_profile=root/'invalid-profile'
    with Window(invalid_profile,folder,malformed) as w:
        w.key(0x24)
        for _ in range(4):w.key(0x27)
        selection(w,True);check(invalid_profile,malformed.name,(1,3),(1,9))
        w.key(0x37);w.click(53,17);w.click(76,127)
        assert malformed.read_bytes()==b'{ 7n: true }'
    print('PASS: UTF-16 endpoint validation on an unfinished JSON key, independent split selection histories, two cursors merge and reappear during shrink, menu and grow alias, reversible subword selection, cursor reset, per-language setting, JSONC string/property and trailing comma ranges')
