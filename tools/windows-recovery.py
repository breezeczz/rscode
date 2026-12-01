"""Exercise crash recovery in genuinely terminated private windows. Only the temporary fixtures are edited."""
import ctypes as ct
import ctypes.wintypes as wt
import json
import pathlib
import tempfile
import time
from windows_fixture import Window,user,callback

def records(profile):
    entries={}
    for file in (profile/'Backups').glob('*/*/*'):
        if not file.is_file() or file.name.endswith('.vsctmp'):continue
        header,separator,body=file.read_bytes().partition(b'\n')
        if not separator:continue
        uri,_,meta=header.decode().partition(' ')
        entries[(file.parents[1].name,uri)]=(file,body,json.loads(meta) if meta else {})
    return entries

def wait_for(check,label,timeout=12):
    end=time.monotonic()+timeout
    while time.monotonic()<end:
        try:
            v=check()
            if v:return v
        except (FileNotFoundError,PermissionError,json.JSONDecodeError):pass
        time.sleep(.065)
    raise AssertionError(label)

def content(profile,uri_end,body):
    return next((r for (_,uri),r in records(profile).items() if uri.endswith(uri_end) and r[1]==body),None)

def layout_files(profile):
    return list((profile/'User/workspaceStorage').glob('*/layout.json'))

def layout(profile):
    paths=layout_files(profile)
    return json.loads(paths[0].read_bytes()) if len(paths)==1 else {}

def leaf_groups(node):
    if node['type']=='leaf':yield node['data']
    else:
        for child in node['data']:yield from leaf_groups(child)

def answer_private_confirmation(w,button,shell_overwrite=False):
    # Only operate on the modal dialog belonging to this test process.
    user.GetDlgItem.argtypes=[wt.HWND,ct.c_int]
    user.GetDlgItem.restype=wt.HWND
    user.IsWindowEnabled.argtypes=[wt.HWND]
    user.IsWindow.argtypes=[wt.HWND]
    user.GetClassNameW.argtypes=[wt.HWND,wt.LPWSTR,ct.c_int]
    found=[]
    @callback
    def inspect(hwnd,_):
        pid=wt.DWORD();user.GetWindowThreadProcessId(hwnd,ct.byref(pid))
        if pid.value==w.proc.pid:
            cls=ct.create_unicode_buffer(100);user.GetClassNameW(hwnd,cls,100)
            if cls.value=="#32770" and user.IsWindowEnabled(hwnd):
                if not shell_overwrite and user.GetDlgItem(hwnd,button):
                    found.append((hwnd,None))
                elif shell_overwrite:
                    # IFileSaveDialog uses a task dialog with nested buttons and no numeric Yes ID.
                    buttons=[]
                    @callback
                    def child(ch,_):
                        name=ct.create_unicode_buffer(64);user.GetClassNameW(ch,name,64)
                        if name.value=='Button' and user.IsWindowEnabled(ch):buttons.append(ch)
                        return True
                    user.EnumChildWindows(hwnd,child,0)
                    if len(buttons)==2 and not user.GetDlgItem(hwnd,1):
                        found.append((hwnd,buttons[0]))
        return True
    def find():
        user.EnumWindows(inspect,0)
        return found[0] if found else None
    dialog,control=wait_for(find,'expected explicit save/discard dialog')
    if control:user.PostMessageW(control,0x00f5,0,0)  # BM_CLICK on the shell's first (Yes) button
    else:user.PostMessageW(dialog,0x111,button,0)
    wait_for(lambda:not user.IsWindow(dialog),'confirmation dialog did not close')

def save_as(w,target):
    w.click(53,17);w.click(76,49+4*26)
    edits=[]
    @callback
    def find_edit(hwnd,_):
        cls=ct.create_unicode_buffer(80);user.GetClassNameW(hwnd,cls,80)
        if cls.value=='Edit' and user.IsWindowEnabled(hwnd) and user.GetDlgCtrlID(hwnd)==1001:edits.append(hwnd)
        return True
    @callback
    def find_dialog(hwnd,_):
        pid=wt.DWORD();user.GetWindowThreadProcessId(hwnd,ct.byref(pid));cls=ct.create_unicode_buffer(80);user.GetClassNameW(hwnd,cls,80)
        if pid.value==w.proc.pid and cls.value=='#32770':
            user.EnumChildWindows(hwnd,find_edit,0)
            if edits:dialogs.append(hwnd)
        return True
    dialogs=[]
    def seek():
        edits.clear();dialogs.clear();user.EnumWindows(find_dialog,0);return bool(dialogs)
    wait_for(seek,'Save As dialog did not appear')
    user.SendMessageW.argtypes=[wt.HWND,wt.UINT,wt.WPARAM,wt.LPARAM]
    text=ct.create_unicode_buffer(str(target));user.SendMessageW(edits[-1],0x000c,0,ct.cast(text,ct.c_void_p).value)
    user.PostMessageW(dialogs[0],0x111,1,0)

def killed(w):
    w.proc.kill();w.proc.wait(timeout=8)

def save(w):w.click(53,17);w.click(76,49+3*26)
def fresh(w):w.click(53,17);w.click(76,49)

with tempfile.TemporaryDirectory(prefix='rscode-crash-recovery-') as tmp:
    root=pathlib.Path(tmp);proj=root/'项目';proj.mkdir();profile=root/'profile'
    src=proj/'main.rs';original=b'\xef\xbb\xbf'+'甲😀\r\nsecond\r\n'.encode()
    src.write_bytes(original);dirty=original[:3]+b'9'+original[3:]
    with Window(profile,proj,src) as w:
        w.click(w.left+91,99);w.key(0x24);w.key(0x39)
        fresh(w);w.key(0x37);w.key(0x38)
        w.click(202,17);w.click(225,49+4*26)
        file=wait_for(lambda:content(profile,'/main.rs',dirty),'missing dirty file snapshot')
        assert 'rsCodeFingerprint' in file[2] and file[2]['typeId']==''
        wait_for(lambda:content(profile,'untitled:Untitled-1',b'78'),'missing untitled snapshot')
        def checkpoint():
            state=layout(profile)
            if state and state['editorpart.state']:
                leaves=list(leaf_groups(state['editorpart.state']['serializedGrid']['root']))
                if len(leaves)==2:return state
        previous=wait_for(checkpoint,'open split and active tab were not checkpointed')
        assert src.read_bytes()==original
        killed(w)
    with Window(profile,proj) as w:
        w.key(0x33)
        wait_for(lambda:content(profile,'untitled:Untitled-1',b'783'),'untitled content or caret was not recovered')
        assert src.read_bytes()==original
    after=layout(profile)
    assert after['editorpart.state']==previous['editorpart.state']
    with Window(profile,proj,src) as w:
        save(w)
        wait_for(lambda:src.read_bytes()==dirty,'Save did not publish recovered file bytes')
        wait_for(lambda:not any(u.endswith('/main.rs') for _,u in records(profile)),'saved file backup remained')
    assert content(profile,'untitled:Untitled-1',b'783')

    # Quit immediately after an edit, then modify the original externally. A normal save must not overwrite it.
    p2=root/'conflict';project2=root/'other';project2.mkdir();f=project2/'data.json';f.write_bytes(b'123')
    with Window(p2,project2,f) as w:
        w.key(0x24);w.key(0x39)
    assert content(p2,'/data.json',b'9123'),'shutdown must flush before debounce expires'
    f.write_bytes(b'external')
    with Window(p2,project2,f) as w:
        save(w);assert f.read_bytes()==b'external'
        w.key(0x23);w.key(0x34)
        wait_for(lambda:content(p2,'/data.json',b'91234'),'external conflict lost unsaved contents')
        killed(w)
    f.unlink()  # simulate an external deletion while the private editor is stopped
    with Window(p2,project2) as w:
        assert not f.exists()
        save(w);wait_for(lambda:f.is_file() and f.read_bytes()==b'91234','explicit save did not recreate missing original')
    assert not records(p2)

    # Two processes sharing one profile and path have independent layouts and working copies.
    p3=root/'shared';project3=root/'same';project3.mkdir();f3=project3/'same.rs';f3.write_bytes(b'abc')
    with Window(p3,project3,f3) as a,Window(p3,project3,f3) as b:
        a.key(0x24);a.key(0x31);b.key(0x24);b.key(0x32)
        wait_for(lambda:content(p3,'/same.rs',b'1abc') and content(p3,'/same.rs',b'2abc'),'concurrent backups did not stay separate')
        assert len({slot for slot,_ in records(p3)})==2
        killed(a);killed(b)
    with Window(p3,project3) as a,Window(p3,project3) as b:
        a.key(0x23);a.key(0x33);b.key(0x23);b.key(0x34)
        wait_for(lambda:content(p3,'/same.rs',b'1abc3') and content(p3,'/same.rs',b'2abc4'),'independent windows did not recover their own content')
        killed(a);killed(b)
    assert f3.read_bytes()==b'abc'
    # Restoring a backup must also work when no tab checkpoint survives.
    orphan_profile=root/'no-layout';orph=root/'orphan';orph.mkdir();f=orph/'lost.rs';f.write_bytes(b'abc')
    with Window(orphan_profile,orph,f) as w:
        w.key(0x24);w.key(0x35)
        wait_for(lambda:content(orphan_profile,'/lost.rs',b'5abc'),'orphan seed')
        killed(w)
    for path in layout_files(orphan_profile):path.unlink()
    with Window(orphan_profile,orph) as w:
        save(w);assert f.read_bytes()==b'5abc'
    assert not records(orphan_profile)

    off=root/'disabled';(off/'User').mkdir(parents=True);(off/'User/settings.json').write_text('{"files.hotExit":"off"}')
    with Window(off,orph,f) as w:
        w.key(0x24);w.key(0x39)
        wait_for(lambda:content(off,'/lost.rs',b'95abc'),'crash backups should run with hot exit disabled')
        w.post(0x10,0,0);answer_private_confirmation(w,2);time.sleep(.2)
        assert w.proc.poll() is None and content(off,'/lost.rs',b'95abc')
        w.post(0x10,0,0);answer_private_confirmation(w,7);w.proc.wait(timeout=8)
    assert f.read_bytes()==b'5abc' and not records(off)

    batch=root/'bulk';batch.mkdir();bp=root/'batch-profile';a=batch/'a.rs';b=batch/'b.rs';a.write_bytes(b'a');b.write_bytes(b'b')
    with Window(bp,batch,a) as w:
        w.key(0x24);w.key(0x31);w.click(202,17);w.click(225,49+4*26)
        w.explorer(1);w.key(0x24);w.key(0x32);w.click(w.left+32,50)
        w.palette('workbench.files.action.saveAllInGroup');assert a.read_bytes()==b'1a' and b.read_bytes()==b'b'
        w.palette('saveAll');assert b.read_bytes()==b'2b'
        fresh(w);w.key(0x38);w.palette('workbench.action.files.saveFiles')
        wait_for(lambda:content(bp,'untitled:Untitled-1',b'8'),'Save Files must leave untitled editors dirty')
    # A no-folder launch restores the empty-window namespace, and Save As retires the untitled identity.
    empty=root/'empty-profile';new_path=root/'saved-draft.rs'
    with Window(empty,None) as w:
        w.key(0x36);w.key(0x37);wait_for(lambda:content(empty,'untitled:Untitled-1',b'67'),'empty window backup missing');killed(w)
    with Window(empty,None) as w:
        w.key(0x38);wait_for(lambda:content(empty,'untitled:Untitled-1',b'678'),'empty-window restore failed')
        save_as(w,new_path)
        wait_for(lambda:new_path.is_file() and new_path.read_bytes()==b'678','Save As did not write recovered draft')
        wait_for(lambda:not records(empty),'obsolete untitled backup survived Save As')
    with Window(empty,None) as w:
        w.key(0x23);w.key(0x39);save(w);assert new_path.read_bytes()==b'6789'
    merge=root/'merge-project';merge.mkdir();mp=root/'merge-profile';left=merge/'a.rs';right=merge/'b.rs'
    left.write_bytes(b'A');right.write_bytes(b'B')
    with Window(mp,merge,left,right) as w:
        w.key(0x24);w.key(0x32);w.click(w.left+32,50);w.key(0x24);w.key(0x31)
        wait_for(lambda:content(mp,'/a.rs',b'1A') and content(mp,'/b.rs',b'2B'),'expected two independent models before Save As')
        save_as(w,right);answer_private_confirmation(w,6,shell_overwrite=True);answer_private_confirmation(w,7)
        assert right.read_bytes()==b'B' and left.read_bytes()==b'A'
        assert content(mp,'/a.rs',b'1A') and content(mp,'/b.rs',b'2B')
        save_as(w,right);answer_private_confirmation(w,6,shell_overwrite=True);answer_private_confirmation(w,6)
        wait_for(lambda:right.read_bytes()==b'1A' and not records(mp),'Save As did not coalesce and retire both backups')
    state=layout(mp)['editorpart.state'];group=next(leaf_groups(state['serializedGrid']['root']))
    assert len(group['editors'])==1 and 'b.rs' in group['editors'][0]['value'],group
    print("PASS: Save As target collision, Save As and empty-window recovery, save scopes, discard/cancel, missing layout, forced termination, dirty UTF-8/BOM/CRLF, untitled shared split, last-window hot exit, external changes, orphan recovery, save cleanup, independent processes")

