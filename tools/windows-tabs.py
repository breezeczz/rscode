"""Exercise Explorer, tab and group commands against a private Windows workspace."""
import json
import pathlib
import tempfile
from windows_fixture import Window

def editor_view(profile,name):
    state=json.loads(next(profile.glob("User/workspaceStorage/*/layout.json")).read_bytes())
    matches=[v for group in state["editors"].values() for path,v in group.items() if pathlib.PureWindowsPath(path).name==name]
    assert len(matches)==1,matches
    return matches[0]

def groups(profile):
    state=json.loads(next(profile.glob("User/workspaceStorage/*/layout.json")).read_bytes())["editorpart.state"]
    def leaves(node):
        if node["type"]=="branch":
            for child in node["data"]:yield from leaves(child)
        else:
            g=node["data"]
            names=[pathlib.PurePosixPath(json.loads(e["value"])["resourceJSON"]["path"]).name for e in g["editors"]]
            yield names,names[g["preview"]] if "preview" in g else None,g.get("sticky",-1),g.get("locked",False),names[g["mru"][0]]
    return list(leaves(state["serializedGrid"]["root"]))

with tempfile.TemporaryDirectory(prefix="rscode-tab-lifecycle-") as tmp:
    root=pathlib.Path(tmp);folder=root/"files";folder.mkdir();profile=root/"profile"
    for name in "abcde":(folder/(name+".rs")).write_bytes(b"let x = 1;")
    (folder/"e.rs").write_bytes(b"let x = 1;\n"*90)
    with Window(profile,folder,folder/"a.rs") as w:
        w.explorer(1);w.explorer(2)
    saved=groups(profile)
    assert saved==[(["a.rs","c.rs"],"c.rs",-1,False,"c.rs")],saved
    with Window(profile,folder) as w:
        w.click(w.left+90,100);w.key(0x24);w.key(0x39);w.click(53,17);w.click(76,127)
        assert (folder/"c.rs").read_bytes()==b"9let x = 1;",{p.name:p.read_bytes() for p in folder.iterdir()}
        w.explorer(1);w.explorer(1)
        x=w.left+98*2+32
        w.click(x,50,"right");w.click(x+20,50+16+5*26)
        w.click(w.left+32,50,"middle")
        w.explorer(3)
    saved=groups(profile)
    assert saved==[(["b.rs","d.rs","a.rs","c.rs"],"d.rs",0,False,"d.rs")],saved
    with Window(profile,folder) as w:
        w.click(w.left+32,50)
        w.click(53,17);w.click(76,49+5*26)
        w.palette("workbench.action.lockEditorGroup")
        w.explorer(4)
    saved=groups(profile)
    assert len(saved)==2,saved
    assert saved[0]==(["b.rs","d.rs","a.rs","c.rs"],"d.rs",0,True,"d.rs"),saved
    assert saved[1]==(["e.rs"],"e.rs",-1,False,"e.rs"),saved
    with Window(profile,folder) as w:
        w.explorer(4);w.explorer(4)
        w.click(236,17);w.click(259,49);w.key(0x37);w.key(0x30);w.key(0x0d);w.key(0x23)
    prior_view=editor_view(profile,"e.rs")
    assert prior_view["top"]>0 and prior_view["selections"][0]["active"]=={"line":70,"column":11},prior_view
    final=groups(profile)
    assert final==[saved[0],(["e.rs"],None,-1,False,"e.rs")],final
    with Window(profile,folder) as w:
        w.drag((w.left+w.width)/2+28,w.left+83)
    assert editor_view(profile,"e.rs")==prior_view,(editor_view(profile,"e.rs"),prior_view)
    moved=groups(profile)
    assert moved==[(["b.rs","e.rs","d.rs","a.rs","c.rs"],"d.rs",0,True,"e.rs")],moved
    with Window(profile,folder) as w:
        w.drag(w.left+98+30,w.left+12)
    reordered=groups(profile)
    assert reordered==[(["e.rs","b.rs","d.rs","a.rs","c.rs"],"d.rs",1,True,"e.rs")],reordered
    with Window(profile,folder) as w:
        w.palette("workbench.action.toggleKeepEditors")
        w.explorer(3)
        w.palette("workbench.action.closeOtherEditors")
        w.explorer(2)
    kept=groups(profile)
    assert kept==[(["e.rs","b.rs","d.rs"],None,1,True,"d.rs"),(["c.rs"],None,-1,False,"c.rs")],kept
    with Window(profile,folder) as w:
        w.explorer(0)
    restored=groups(profile)
    assert restored==[kept[0],(["c.rs","a.rs"],None,-1,False,"a.rs")],restored
    print("PASS: persisted preview setting, bulk close, cross-group drag and sticky-boundary reorder, preview replacement, dirty and double-click pinning, sticky tabs, protected close, locked group routing and restart")
