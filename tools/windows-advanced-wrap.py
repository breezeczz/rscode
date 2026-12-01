"""Check the projected rows actually painted by Direct2D, and edit a wrapped row using its measured glyph positions."""
import bisect
import ctypes as ct
import json
import math
import os
import pathlib
import subprocess
import time
from windows_fixture import Window,binary,wt,user,private_workspace

def capture(project,file,scene,scale,root):
    out=root/f'{scene}-{scale}.json'
    startup=subprocess.STARTUPINFO();startup.dwFlags|=subprocess.STARTF_USESHOWWINDOW;startup.wShowWindow=0
    subprocess.run([str(binary),'--layout-check',str(project),str(file),scene,str(scale),str(out)],startupinfo=startup,timeout=60,check=True)
    assert out.with_suffix('.png').stat().st_size>1000
    return json.loads(out.read_bytes())

def save(w):
    w.click(53,17);w.click(76,127)

def click_column(w,profile,file,x,y,column):
    deadline=time.monotonic()+12
    while time.monotonic()<deadline:
        w.click(x,y)
        # Wait for the same idle checkpoint that the editor writes after a real selection change.
        until=time.monotonic()+1
        while time.monotonic()<until:
            try:
                data=json.loads(next(profile.glob('User/workspaceStorage/*/layout.json')).read_bytes())
                group=data['editors'][str(data['editorpart.state']['activeGroup'])]
                view=next(v for k,v in group.items() if pathlib.PureWindowsPath(k).name==file.name)
                if view['selections'][0]['active']=={'line':1,'column':column}:return
            except (OSError,KeyError,StopIteration,json.JSONDecodeError):pass
            time.sleep(.06)
    raise AssertionError(f'click did not reach logical column {column}')

def ink_counts(image,regions,scale,red=False):
    env=dict(os.environ,RSCODE_IMAGE=str(image),RSCODE_RED=str(int(red)),RSCODE_REGIONS=json.dumps([[round(v*scale) for v in r] for r in regions]))
    script="""Add-Type -AssemblyName System.Drawing
$b=[System.Drawing.Bitmap]::new($env:RSCODE_IMAGE)
try {foreach($r in ($env:RSCODE_REGIONS|ConvertFrom-Json)){
 $n=0;for($y=$r[1];$y -lt $r[3];$y++){for($x=$r[0];$x -lt $r[2];$x++){$c=$b.GetPixel($x,$y);if(($env:RSCODE_RED -eq "0" -and $c.G -gt 110) -or ($env:RSCODE_RED -eq "1" -and $c.R -ge 140 -and $c.G -lt 15 -and $c.B -lt 15)){$n++}}};$n
}} finally {$b.Dispose()}"""
    return [int(x) for x in subprocess.check_output(['powershell.exe','-NoProfile','-NonInteractive','-Command',script],env=env,creationflags=subprocess.CREATE_NO_WINDOW).split()]

def close_settings(w):
    w.click(53,17);w.click(76,49+5*26)

with private_workspace() as tmp:
    root=pathlib.Path(tmp);project=root/'project';project.mkdir();settings=project/'.vscode/settings.json';settings.parent.mkdir()
    reference=json.loads(pathlib.Path(os.getenv('RSCODE_ADVANCED_WRAP_FIXTURE',pathlib.Path(__file__).parent.parent/'tests/fixtures/advanced-wrap.json')).read_bytes())
    samples=[s for s in reference['cases'] if s['font']=='Segoe UI' and s['columns']==10 and s['indent']==1 and not s['injections'] and '\0' not in s['text']]
    file=project/'layout.txt';file.write_bytes('\r\n'.join(s['text'] for s in samples).encode())
    options={'editor.wrappingStrategy':'advanced','editor.wordWrap':'wordWrapColumn','editor.wordWrapColumn':10,
             'editor.fontFamily':'Segoe UI','editor.fontSize':16,'editor.lineHeight':22,'editor.wrappingIndent':'same','editor.detectIndentation':False,'editor.tabSize':4}
    settings.write_text(json.dumps(options),encoding='utf8')
    reports=[]
    for scale in [1,1.5]:
        data=capture(project,file,'advanced',scale,root);a=data['advanced'];assert a['ready'] and not a['monospace'],a['half']
        assert a['lines']==[s['out'] for s in samples],(a['lines'],[s['out'] for s in samples])
        row=a['rows'][1];assert (row['from'],row['to'])==(9,15),row
        assert row['samples'][2][0]==row['samples'][2][2]==11,row
        reports.append((data,a))
    assert reports[0][1]['lines']==reports[1][1]['lines']
    with Window(root/'active',project,file) as w:
        data,a=reports[0];row=a['rows'][1];x=row['x']-data['parts']['workbench.parts.editor'][0]+row['samples'][2][1]
        click_column(w,root/'active',file,w.left+x,row['y']+8,12);w.key(0x37);save(w)
        assert file.read_bytes().startswith(b'iiiiiiii WW7WWWWW WWW word next\r\n'),file.read_bytes()[:50]
        w.click(96,17);w.click(119,49);save(w)
        assert file.read_bytes().startswith(samples[0]['text'].encode()+b'\r\n')
    # The first model includes both a space-only inlay and an inlay with displayed content.
    boxes=project/'boxes.txt';boxes.write_text('a b\nab end\n漢W漢i\n \tABC',encoding='utf8')
    options.update({'editor.fontFamily':'Consolas','editor.fullwidthCharacterWidth':'twoCells',
                    'editor.wordWrapColumn':60,'editor.fontSize':14})
    settings.write_text(json.dumps(options),encoding='utf8')
    for scale in [1,1.5]:
        a=capture(project,boxes,'advanced-boxes',scale,root)['advanced']
        assert a['ready'] and a['monospace'],a
        rows=a['rows'];space=a['space']
        assert math.isclose(rows[0]['samples'][1][1],space+28,abs_tol=.15),rows[0]
        assert math.isclose(rows[1]['width'],6*space+42,abs_tol=.16),rows[1]
        assert math.isclose(rows[2]['samples'][1][1],2*space,abs_tol=.15),rows[2]
        assert math.isclose(rows[2]['samples'][3][1],5*space,abs_tol=.2),rows[2]
        assert math.isclose(rows[3]['samples'][2][1],4*space,abs_tol=.15),rows[3]
        regions=[(rr['x']+space+2,rr['y']+1,rr['x']+space+width-1,rr['y']+rr['h']-1) for rr,width in [(rows[0],28),(rows[1],42)]]
        counts=ink_counts(root/f'advanced-boxes-{scale}.png',regions,scale)
        assert counts[0]<=2 and counts[1]>=12,counts
    axes_file=project/'axes.txt';widths=[]
    for wdth in [75,100]:
        fixture=[c for c in reference['cases'] if c['font']=='Bahnschrift' and c['variations']==f"'wdth' {wdth}, 'wght' 620"]
        assert len(fixture)==3
        axes_file.write_bytes('\r\n'.join(c['text'] for c in fixture).encode())
        axis_config={**options,'editor.fontFamily':'Bahnschrift','editor.fontSize':20,'editor.wordWrapColumn':13,
                     'editor.letterSpacing':1.5,'editor.fontVariations':fixture[0]['variations'],'editor.fontLigatures':fixture[0]['features']}
        settings.write_text(json.dumps(axis_config),encoding='utf8')
        report=capture(project,axes_file,'advanced-axes',1,root)['advanced']; sample=report['font']
        assert sample['axes']['wdth']==wdth and sample['axes']['wght']==620 and sample['features']=={'kern':0,'liga':0} and sample['trailing']==1.5,sample
        assert report['lines']==[c['out'] for c in fixture],(wdth,report['half'],fixture[0]['half'],report['lines'],[c['out'] for c in fixture])
        widths.append(report['rows'][0]['samples'][1][1])
    assert widths[0]<widths[1],widths
    resized=project/'resize.txt';resized.write_bytes(b'X'*400)
    tmp_settings={**options,'editor.wordWrap':'on','editor.wrappingIndent':'none'}
    settings.write_text(json.dumps(tmp_settings),encoding='utf8')
    a=capture(project,resized,'advanced-resize',1,root)['advanced'];old=a['beforeResize']
    assert old['columns']>a['columns']+10 and old['breaks'][0]>a['lines'][0]['breaks'][0]+10
    for column,first in [(old['columns'],old['breaks'][0]),(a['columns'],a['lines'][0]['breaks'][0])]:
        assert abs(first-column)<=1,(first,column)
    special=project/'controls.txt';special.write_text('A\x1b\u2066B\u0085C',encoding='utf8')
    for controls in [True,False]:
        settings.write_text(json.dumps({**options,'editor.wordWrapColumn':60,'editor.renderControlCharacters':controls}),encoding='utf8')
        a=capture(project,special,'advanced-controls',1,root)['advanced'];row=a['rows'][0]
        if controls:assert math.isclose(row['samples'][3][1]-row['samples'][2][1],8*a['space'],abs_tol=.2),row
        rect=(row['x']+a['space']+1,row['y']+1,row['x']+2*a['space']-1,row['y']+row['h']-1)
        count=ink_counts(root/'advanced-controls-1.png',[rect],1,red=True)[0]
        assert (count>12)==controls,(count,controls)
    # Change strategy via the real settings glyph. A simple-only profile has no layout host cache.
    profile=root/'switch';options.update({'editor.wrappingStrategy':'simple','editor.fontFamily':'Segoe UI','editor.fontSize':16,'editor.wordWrapColumn':10})
    settings.write_text(json.dumps(options,indent=2),encoding='utf8')
    # This settings file wraps its own JSON. Find the first visual row of the preference from its model offset.
    settings_lines=settings.read_bytes().decode('utf8').splitlines(keepends=True)
    line=next(i for i,s in enumerate(settings_lines) if '"editor.wrappingStrategy"' in s)
    start=sum(len(s.encode('utf-16-le'))//2 for s in settings_lines[:line])
    rows=capture(project,settings,'advanced-settings',1,root)['advanced']['rows']
    hit=next(r for r in rows if r['samples'][0][0]==start)
    with Window(profile,project,file) as w:
        assert not (profile/'Cache/advanced-wrap').exists()
        w.palette('workbench.action.openWorkspaceSettingsFile')
        y=hit['y']+hit['h']/2
        w.click(w.left+9,y);w.click(w.left+33,y+16+26)
        assert json.loads(settings.read_bytes())['editor.wrappingStrategy']=='advanced'
        close_settings(w)
        end=time.monotonic()+8
        while not (profile/'Cache/advanced-wrap').exists() and time.monotonic()<end:time.sleep(.06)
        assert (profile/'Cache/advanced-wrap').is_dir()
        click_column(w,profile,file,w.left+x,reports[0][1]['rows'][1]['y']+8,12);w.key(0x38);save(w)
        assert file.read_bytes().startswith(b'iiiiiiii WW8WWWWW WWW word next\r\n'),file.read_bytes()[:50]
    options.update({'editor.wrappingStrategy':'simple','editor.accessibilitySupport':'on','editor.wrappingIndent':'deepIndent'})
    settings.write_text(json.dumps(options),encoding='utf8')
    a=capture(project,file,'advanced-accessibility',1,root)['advanced']
    assert a['ready'] and all(not p or p['indent']==0 for p in a['lines'])
    large=project/'large.txt';large.write_bytes(b'long line here\n'*300001)
    a=capture(project,large,'advanced-large',1,root)['advanced']
    assert not a['ready'] and all(p is None for p in a['lines'])
    # A storage failure is local to this request. Switching wrapping off and on retries.
    broken=root/'retry';cache=broken/'Cache/advanced-wrap';cache.parent.mkdir(parents=True);cache.write_bytes(b'fixture')
    options.update({'editor.accessibilitySupport':'off','editor.wrappingStrategy':'advanced','editor.wrappingIndent':'same'})
    settings.write_text(json.dumps(options),encoding='utf8')
    file.write_bytes(samples[0]['text'].encode()+b'\r\nsecond')
    with Window(broken,project,file) as w:
        w.click(w.left+160,119);w.key(0x24);w.key(0x39);save(w)
        assert file.read_bytes().endswith(b'\r\n9second')
        cache.unlink()
        for _ in range(2):w.click(202,17);w.click(225,49+7*26)
        click_column(w,broken,file,w.left+x,reports[0][1]['rows'][1]['y']+8,12)
        w.key(0x36);save(w)
        assert file.read_bytes().startswith(b'iiiiiiii WW6WWWWW')
    scroll_file=project/'scroll.txt';scroll_file.write_text('X'*2500,encoding='utf8')
    scroll_profile=root/'scroll-profile';scroll_cfg={**options,'editor.fontFamily':'Consolas','editor.fontSize':14,'editor.wordWrapColumn':10}
    settings.write_text(json.dumps(scroll_cfg),encoding='utf8')
    def state_file():return next(scroll_profile.glob('User/workspaceStorage/*/layout.json'))
    def saved():
        state=json.loads(state_file().read_bytes())
        return next(v for group in state['editors'].values() for path,v in group.items() if pathlib.PureWindowsPath(path).name==scroll_file.name)
    measured=capture(project,scroll_file,'advanced-scroll',1,root)
    anchor_row=measured['advanced']['rows'][1]
    anchor_x=anchor_row['x']-measured['parts']['workbench.parts.editor'][0]+anchor_row['samples'][1][1]
    with Window(scroll_profile,project,scroll_file) as w:
        # A click near the left of row 2 distinguishes the projected line from the unwrapped initial frame.
        click_column(w,scroll_profile,scroll_file,w.left+anchor_x,anchor_row['y']+5,anchor_row['samples'][1][0]+1)
        w.key(0x24)
        x=round((w.left+125)*w.scale);y=round(130*w.scale)
        w.post(0x200,0,x|(y<<16));time.sleep(.06)
        pt=wt.POINT(x,y);user.ClientToScreen(w.hwnd,ct.byref(pt))
        for _ in range(7):
            w.post(0x20a,(-120&0xffff)<<16,(pt.x&0xffff)|((pt.y&0xffff)<<16));time.sleep(.055)
    initial=saved();assert initial['top']>1 and initial['firstPosition']['column']>10,initial
    with Window(scroll_profile,project) as w:time.sleep(.8)
    reopened=saved()
    for key in ['top','topDelta','firstPosition','firstPositionDeltaTop']:assert initial[key]==reopened[key],(initial,reopened)
    # Earlier archives saved only visual rows. Preserve that row until the new projection is ready.
    path=state_file();legacy=json.loads(path.read_bytes())
    for group in legacy['editors'].values():
        for v in group.values():
            v.pop('firstPosition',None);v.pop('firstPositionDeltaTop',None)
    path.write_text(json.dumps(legacy),encoding='utf8')
    with Window(scroll_profile,project) as w:time.sleep(.8)
    assert saved()['firstPosition']==initial['firstPosition']
    scroll_cfg['editor.wordWrapColumn']=13;settings.write_text(json.dumps(scroll_cfg),encoding='utf8')
    breaks=capture(project,scroll_file,'advanced-restore',1,root)['advanced']['lines'][0]['breaks']
    start=initial['firstPosition']['column']-1;row=bisect.bisect_right(breaks,start)
    with Window(scroll_profile,project) as w:time.sleep(.8)
    restored=saved();assert restored['top']==row and restored['firstPosition']['column']==(1 if not row else breaks[row-1]+1),(restored,row,initial)
    print('PASS: model-position and legacy scroll restoration across reflow, viewport resize, rendered control character pixels, variable font axes and spacing, accessibility and large models, retry after storage failure, measured and painted inline objects, real browser line breaks at both DPI settings, proportional-font clicks and Undo, two-cell CJK, fixed-width and empty inlays, tabs and live strategy change')
