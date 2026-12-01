"""Drive a private rsCode window with Win32 messages. The desktop clipboard is untouched."""
import ctypes as ct
from ctypes import wintypes as wt
import json, os, pathlib, subprocess, sys, tempfile, time

user = ct.WinDLL("user32", use_last_error=True)
user.SetProcessDpiAwarenessContext(ct.c_void_p(-4))
user.PostMessageW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]
user.GetDpiForWindow.argtypes = [wt.HWND]
user.GetWindowThreadProcessId.argtypes = [wt.HWND, ct.POINTER(wt.DWORD)]
user.GetWindowTextW.argtypes = [wt.HWND, wt.LPWSTR, ct.c_int]
callback = ct.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
user.EnumWindows.argtypes = [callback, wt.LPARAM]
binary = pathlib.Path(sys.argv[1] if len(sys.argv)>1 else pathlib.Path(__file__).resolve().parents[1]/"target/release/rscode.exe")
with tempfile.TemporaryDirectory(prefix="rscode-input-") as folder:
    project=pathlib.Path(folder)/'fixture';project.mkdir();profile=pathlib.Path(folder)/'profile'
    extra=project/'other.rs';column_rows=b'\n    123xxx\n    456xxx\n    789xxx';extra.write_bytes(b'let sample = sample;'+column_rows)
    path=project/'test.json'
    payload='a'*190+'中文😀}]['
    path.write_bytes('{"x":"中文😀"}'.replace('中文😀',payload).encode("utf8"))
    startup=subprocess.STARTUPINFO()
    startup.dwFlags|=subprocess.STARTF_USESHOWWINDOW
    startup.wShowWindow=0
    proc=subprocess.Popen([str(binary),'--user-data-dir',str(profile),str(project),str(extra),str(path)], startupinfo=startup)
    try:
        hwnds=[]
        @callback
        def collect(hwnd,unused):
            pid=wt.DWORD()
            user.GetWindowThreadProcessId(hwnd,ct.byref(pid))
            if pid.value==proc.pid:
                title=ct.create_unicode_buffer(128)
                user.GetWindowTextW(hwnd,title,128)
                if title.value=="rsCode": hwnds.append(hwnd)
            return True
        for _ in range(60):
            user.EnumWindows(collect,0)
            if hwnds:break
            time.sleep(.05)
        assert hwnds,"No workbench window"
        hwnd=hwnds[0]
        scale=user.GetDpiForWindow(hwnd)/96
        time.sleep(.25)
        def post(msg,w=0,l=0):
            if not user.PostMessageW(hwnd,msg,w,l):
                raise ct.WinError(ct.get_last_error())
        def click(x,y):
            lp=round(x*scale)|(round(y*scale)<<16)
            post(0x200,0,lp);time.sleep(.04);post(0x201,1,lp);post(0x202,0,lp);time.sleep(.10)
        def key(vk):
            lp=1+(user.MapVirtualKeyW(vk,0)<<16)
            post(0x100,vk,lp);time.sleep(.04);post(0x101,vk,lp|0xc0000000);time.sleep(.05)
        def menu(x,row):
            click(x,17);click(x+23,49+row*26)
        def save():menu(53,3)
        def disk(expected):
            actual=None
            for _ in range(25):
                try:
                    actual=path.read_bytes()
                except (PermissionError,FileNotFoundError):
                    # ReplaceFileW can briefly hold the destination while the save is committing.
                    pass
                if actual==expected: return
                time.sleep(.07)
            raise AssertionError((actual,expected))
        click(368,51);click(450,100);menu(140,6);menu(140,6);key(0x39);save()
        assert extra.read_bytes()==b'let 9 = 9;'+column_rows,extra.read_bytes()
        menu(96,0);menu(96,9);save();assert extra.read_bytes()==b'// let sample = sample;'+column_rows,extra.read_bytes()
        menu(96,0);save();assert extra.read_bytes()==b'let sample = sample;'+column_rows
        # Middle-drag a visual rectangle over three rows. A single type operation replaces all three.
        def pointer(msg,x,y,buttons):
            lp=round(x*scale)|(round(y*scale)<<16);post(msg,buttons,lp);time.sleep(.1)
        pointer(0x200,442,119,0);pointer(0x207,442,119,0x10)
        pointer(0x200,465,157,0x10);pointer(0x208,465,157,0);key(0x30);save()
        assert extra.read_bytes()==b'let sample = sample;'+b'\n    0xxx'*3,extra.read_bytes()
        menu(96,0);save();assert extra.read_bytes()==b'let sample = sample;'+column_rows
        click(474,51)
        original=path.read_bytes()
        # Go to Bracket uses the JSON grammar to skip the closing brace inside the string.
        click(426,100);key(0x24);menu(236,3);key(0x37);save()
        disk(original[:-1]+b'7}')
        menu(96,0);save();disk(original)
        menu(202,7)  # View / Word Wrap
        click(456,119);key(0x32);save()
        changed=path.read_bytes()
        assert changed.count(b'2')==1 and changed.replace(b'2',b'')==original, changed
        assert 35<changed.index(b'2')<len(original)-10, "Click on continuation row used the wrong model offset"
        menu(96,0);save();disk(original);menu(202,7)
        menu(96,5)  # Edit / Select All
        key(0x32);save();disk(b"2")
        menu(96,0);save();disk('{"x":"中文😀"}'.replace('中文😀',payload).encode("utf8"))
        menu(96,8);time.sleep(.25);save();disk('{\r\n    "x": "中文😀"\r\n}'.replace('中文😀',payload).encode("utf8"))
        menu(96,6);key(0x58);key(0x0d);key(0x1b);key(0x38);save()
        disk('{\r\n    "8": "中文😀"\r\n}'.replace('中文😀',payload).encode("utf8"))
        # Collapsing this JSON object hides its property. Its closing brace becomes view row two.
        time.sleep(.35)
        # Releasing outside the fold control cancels the gesture.
        pointer(0x200,398,99,0);pointer(0x201,398,99,1);pointer(0x200,460,119,1);pointer(0x202,460,119,0)
        click(441,119);key(0x23);key(0x32);save()
        disk('{\r\n    "8": "中文😀"2\r\n}'.replace('中文😀',payload).encode("utf8"))
        menu(96,0);save()
        click(398,99)
        click(441,119);key(0x23);key(0x32);save()
        disk('{\r\n    "8": "中文😀"\r\n}2'.replace('中文😀',payload).encode("utf8"))
        menu(96,0);save();disk('{\r\n    "8": "中文😀"\r\n}'.replace('中文😀',payload).encode("utf8"))
        menu(140,8)  # Selection / Column Selection Mode
        menu(202,4);menu(202,6);menu(202,7)
        post(0x10);proc.wait(timeout=5)
        storage=list(profile.glob('User/workspaceStorage/*/layout.json'))
        assert len(storage)==1,storage
        profile_state=profile/'User/globalStorage/layout.json'
        assert json.loads(profile_state.read_bytes())['columnSelection']
        state=json.loads(storage[0].read_bytes());part=state['editorpart.state']
        assert len(part['serializedGrid']['root']['data'])==2 and not state['workbench.panel.hidden'],state
        assert any(v['wordWrap'] for by_path in state['editors'].values() for v in by_path.values())
        proc=subprocess.Popen([str(binary),'--user-data-dir',str(profile)],startupinfo=startup)
        hwnds.clear()
        for _ in range(80):
            user.EnumWindows(collect,0)
            if hwnds:break
            time.sleep(.05)
        assert hwnds,'Restored workbench did not open'
        hwnd=hwnds[0];scale=user.GetDpiForWindow(hwnd)/96;time.sleep(.45)
        menu(96,5);key(0x32);save();disk(b'2')
        post(0x10);proc.wait(timeout=5)
        again=json.loads(storage[0].read_bytes())
        assert json.loads(profile_state.read_bytes())['columnSelection']
        assert again['editorpart.state']==part
        assert not again['workbench.panel.hidden']
        print("PASS: native column drag and grammar-aware bracket jump, folded and wrapped row hit tests, JSON formatting, save/undo, reopen, editor groups and panel restoration")
    finally:
        if proc.poll() is None:proc.terminate();proc.wait()
