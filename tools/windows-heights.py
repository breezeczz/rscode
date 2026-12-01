"""Check pixel row layout, DirectWrite font runs, scrolling and restored partial rows in an isolated workbench."""
import ctypes as ct
import json
import math
import os
import pathlib
import subprocess
import tempfile
import time
from windows_fixture import Window,binary,user,wt

def capture(project,src,scene,scale,folder):
    report=folder/f"{scene}-{scale}.json"
    startup=subprocess.STARTUPINFO();startup.dwFlags|=subprocess.STARTF_USESHOWWINDOW;startup.wShowWindow=0
    subprocess.run([str(binary),"--layout-check",str(project),str(src),scene,str(scale),str(report)],check=True,timeout=30,startupinfo=startup)
    assert report.with_suffix(".png").stat().st_size>1000
    return json.loads(report.read_bytes())

def saved(profile,name):
    state=json.loads(next(profile.glob("User/workspaceStorage/*/layout.json")).read_bytes())
    return next(v for g in state["editors"].values() for p,v in g.items() if pathlib.PureWindowsPath(p).name==name)

def font(row,index,size,weight=None,family=None):
    sample=row["samples"][index];assert math.isclose(sample["size"],size,abs_tol=.001),sample
    if weight is not None:assert sample["weight"]==weight,sample
    if family is not None:assert sample["family"]==family,sample
    return sample

with tempfile.TemporaryDirectory(prefix="rscode-variable-heights-") as tmp:
    root=pathlib.Path(tmp);project=root/"project";project.mkdir();profile=root/"profile"
    config=project/".vscode/settings.json";config.parent.mkdir()
    options={"editor.lineHeight":20,"editor.padding":{"top":5,"bottom":7},"editor.scrollBeyondLastLine":False,
             "editor.tokenColorCustomizations":{"textMateRules":[
                {"scope":"comment","settings":{"fontSize":1.4,"fontFamily":"Courier New","lineHeight":2.5,"fontStyle":"italic underline","foreground":"#ff6600"}},
                {"scope":["keyword","storage.type"],"settings":{"lineHeight":1.55,"fontStyle":"bold","fontSize":1.3}}]},
             "[json]":{"editor.lineHeight":27,"editor.fontSize":16,"editor.fontFamily":"Arial"}}
    def write_settings():config.write_text(json.dumps(options),encoding="utf8")
    write_settings()
    src=project/"main.rs";lines=["// comment","fn main() {","    let x = 1;","    // final","}",*["x"]*80]
    original="\n".join(lines).encode();src.write_bytes(original)
    (project/"side.json").write_text('["example"]',encoding="utf8")
    for scale in (1,1.5):
        for scene,expected in [
            ('heights',[50,31,31,50,20]),
            ('height-zoom',[55,34,34,55,22]),
            ('height-decor',[50,45,45,50,20]),
            ('height-zones',[50,31,31,50,20]),
            ('height-split',[50,31,31,50,20]),
        ]:
            report=capture(project,src,scene,scale,root)
            rows=report['fontRows'];assert [r['height'] for r in rows[:5]]==expected,(scene,rows[:2])
            y=5+(7 if scene=='height-zones' else 0)
            for i,height in enumerate(expected):
                assert rows[i]['top']==y,(scene,rows[i]['top'],y)
                y+=height
                if scene=='height-zones':y+={0:30,2:11}.get(i,0)
            zoom=1.1 if scene=='height-zoom' else 1.
            f=font(rows[0],0,14*1.4*zoom,400,"Courier New")
            assert f["style"]==2 and f["underline"],f
            if scene=='heights':
                if scale==1:base_report=report
                # Verify the shaped run also produced its themed pixels inside the rasterized row.
                png=root/f"{scene}-{scale}.png"
                bounds=[round(report['rows'][0][3]*scale),round((report['editorBodyY']+5)*scale),round(110*scale),round(50*scale)]
                ps='Add-Type -AssemblyName System.Drawing; $b=[Drawing.Bitmap]::new($env:RSCODE_HEIGHT_PNG); try { $p=$env:RSCODE_HEIGHT_RECT.Split(","); $ink=0; for($y=[int]$p[1];$y -lt ([int]$p[1]+[int]$p[3]);$y++){for($x=[int]$p[0];$x -lt ([int]$p[0]+[int]$p[2]);$x++){ $c=$b.GetPixel($x,$y); if($c.R -gt 145 -and $c.G -lt 150 -and $c.B -lt 70){$ink++} }}; if($ink -lt 12){throw "Expected orange comment pixels"} }finally{$b.Dispose()}'
                subprocess.run(['pwsh','-NoProfile','-Command',ps],env={**os.environ,'RSCODE_HEIGHT_PNG':str(png),'RSCODE_HEIGHT_RECT':','.join(map(str,bounds))},check=True)
            if scene=='height-decor':
                f=font(rows[1],0,21.,700,"Courier New");assert f["style"]==2
            else:font(rows[1],0,14*1.3*zoom,700)
            if scene=='height-split':
                assert report['otherRows'][0]['height']==27 and report['otherRows'][0]['font']['family']=='Arial',report['otherRows']
            if scene=='height-zones':assert [s['height'] for s in report['spaces']]==[7,30,11]
    # The large-file worker publishes ranges only for the matching text model and theme.
    large=project/"background.rs";large.write_text("// comment\n"+"let value = 42; // tail\n"*4800,encoding="utf8")
    background=capture(project,large,'heights',1,root)['fontRows']
    assert background[0]['height']==50 and background[1]['height']==50,background[:2]
    options['editor.allowVariableFonts']=False;write_settings()
    plain=capture(project,src,'heights',1,root)['fontRows']
    assert [r['height'] for r in plain[:5]]==[20]*5
    font(plain[0],1,14,400,'Consolas')
    options['editor.allowVariableFonts']=True;write_settings()
    with Window(profile,project,src) as w:
        body=90
        # The first row uses larger Courier New glyphs. Its shaped advance must also drive hit testing.
        sample=base_report
        col=6;gx=sample['fontRows'][0]['samples'][col]['x']
        w.click(w.left+1+sample['contentLeft']+gx+2,body+24);w.key(0x37);w.click(53,17);w.click(76,127)
        assert src.read_bytes()==original[:col]+b'7'+original[col:],src.read_bytes()[:28]
        w.click(96,17);w.click(119,49);w.click(53,17);w.click(76,127);assert src.read_bytes()==original
        w.click(w.left+130,body+5+50+15);w.key(0x24);w.key(0x39);w.click(53,17);w.click(76,127)
        assert src.read_bytes()==original.replace(b'fn main',b'9fn main'),src.read_bytes()[:50]
        w.click(96,17);w.click(119,49);w.click(53,17);w.click(76,127);assert src.read_bytes()==original
        w.click(w.left+35,body+5+50+31+12);w.key(0x38);w.click(53,17);w.click(76,127)
        assert src.read_bytes()==original.replace(b'    let x = 1;\n',b'8')
        w.click(96,17);w.click(119,49);w.click(53,17);w.click(76,127);assert src.read_bytes()==original
        # Scroll from the top into the second line. A notch is three configured default line heights.
        x=round((w.left+135)*w.scale);y=round((body+20)*w.scale);lp=x|(y<<16)
        w.post(0x200,0,lp);time.sleep(.06);p=wt.POINT(x,y);user.ClientToScreen(w.hwnd,ct.byref(p))
        w.post(0x20a,(-120&0xffff)<<16,(p.x&0xffff)|((p.y&0xffff)<<16));time.sleep(.22)
    before=saved(profile,'main.rs')
    assert before['top']==1 and before['topDelta']==5,before
    with Window(profile,project):pass
    after=saved(profile,'main.rs');assert (after['top'],after['topDelta'])==(before['top'],before['topDelta']),after
    with Window(profile,project) as w:
        # Clicking the track below the thumb scrolls, and the partial line can again be persisted.
        w.click(w.width-8,520);time.sleep(.18)
    thumb=saved(profile,'main.rs')
    assert thumb['top']>before['top']+10,thumb
    split_profile=root/'split-profile'
    def inactive_view():
        state=json.loads(next(split_profile.glob('User/workspaceStorage/*/layout.json')).read_bytes())
        part=state['editorpart.state'];active=str(part['activeGroup'])
        return next(v for group,views in state['editors'].items() if group!=active for p,v in views.items() if pathlib.PureWindowsPath(p).name=='main.rs')
    with Window(split_profile,project,src) as w:
        w.click(236,17);w.click(259,49);w.key(0x36);w.key(0x35);w.key(0x0d)
        w.click(202,17);w.click(225,49+4*26)
    before=inactive_view();assert before['top']>1,before
    with Window(split_profile,project) as w:
        w.click(236,17);w.click(259,49);w.key(0x31);w.key(0x0d);w.key(0x24);w.key(0x0d)
        w.click(53,17);w.click(76,127)
        assert src.read_bytes().endswith(original),src.read_bytes()[:31]
    after=inactive_view()
    assert after['top']==before['top']+1 and after['topDelta']==before['topDelta'],(before,after)
    print("PASS: tracked split viewport, shaped glyph hit tests, variable line heights, overlapping ranges, DirectWrite fonts, zoom, split groups, whitespace, native hit tests and pixel-accurate restart")

