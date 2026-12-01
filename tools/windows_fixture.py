"""Private Win32 test window and input helpers for the native workbench."""
import contextlib
import tempfile
import ctypes as ct
import ctypes.wintypes as wt
import pathlib
import subprocess
import sys
import time

user=ct.WinDLL("user32",use_last_error=True)
user.SetProcessDpiAwarenessContext(ct.c_void_p(-4))
user.GetWindowTextW.argtypes=[wt.HWND,wt.LPWSTR,ct.c_int]
user.PostMessageW.argtypes=[wt.HWND,wt.UINT,wt.WPARAM,wt.LPARAM]
user.GetWindowThreadProcessId.argtypes=[wt.HWND,ct.POINTER(wt.DWORD)]
callback=ct.WINFUNCTYPE(wt.BOOL,wt.HWND,wt.LPARAM)
user.EnumWindows.argtypes=[callback,wt.LPARAM]
user.GetDpiForWindow.argtypes=[wt.HWND]
user.GetClientRect.argtypes=[wt.HWND,ct.POINTER(wt.RECT)]
binary=pathlib.Path(sys.argv[1] if len(sys.argv)>1 else pathlib.Path(__file__).resolve().parents[1]/"target/release/rscode.exe")

@contextlib.contextmanager
def private_workspace(prefix='rscode-advanced-wrap-'):
    directory=tempfile.TemporaryDirectory(prefix=prefix)
    try:
        yield directory.name
    finally:
        # The shared system runtime finishes flushing its user-data directory after controller.Close().
        deadline=time.monotonic()+10
        while True:
            try:
                directory.cleanup()
                break
            except OSError:
                if time.monotonic()>=deadline:raise
                time.sleep(.12)

class Window:
    def __init__(self,profile,folder,*args):
        startup=subprocess.STARTUPINFO()
        startup.dwFlags|=subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow=0
        self.proc=subprocess.Popen([str(binary),"--user-data-dir",str(profile),*([str(folder)] if folder is not None else []),*map(str,args)],startupinfo=startup)
        self.hwnd=None
    def __enter__(self):
        @callback
        def visit(hwnd,_):
            pid=wt.DWORD();user.GetWindowThreadProcessId(hwnd,ct.byref(pid))
            title=ct.create_unicode_buffer(32)
            user.GetWindowTextW(hwnd,title,32)
            if pid.value==self.proc.pid and title.value=="rsCode":self.hwnd=hwnd
            return True
        for _ in range(120):
            user.EnumWindows(visit,0)
            if self.hwnd:break
            time.sleep(.025)
        if not self.hwnd:
            self.proc.terminate();self.proc.wait();raise RuntimeError("Window did not open")
        time.sleep(.3)  # Wait for winit to apply the first DPI-aware client resize.
        self.scale=user.GetDpiForWindow(self.hwnd)/96
        rect=wt.RECT();user.GetClientRect(self.hwnd,ct.byref(rect))
        self.width=rect.right/self.scale
        self.left=52+min(300,self.width/4)
        return self
    def post(self,msg,w,l):
        if not user.PostMessageW(self.hwnd,msg,w,l):raise ct.WinError(ct.get_last_error())
    def click(self,x,y,button="left"):
        down,up,mask={"left":(0x201,0x202,1),"right":(0x204,0x205,2),"middle":(0x207,0x208,16)}[button]
        at=round(x*self.scale)|(round(y*self.scale)<<16)
        self.post(0x200,0,at);time.sleep(.025)
        self.post(down,mask,at);self.post(up,0,at);time.sleep(.08)
    def drag(self,src,dst):
        def at(x):return round(x*self.scale)|(round(50*self.scale)<<16)
        self.post(0x200,0,at(src));time.sleep(.06);self.post(0x201,1,at(src));time.sleep(.10)
        self.post(0x200,1,at((src+dst)/2));time.sleep(.08);self.post(0x200,1,at(dst));time.sleep(.12)
        self.post(0x202,0,at(dst));time.sleep(.18)
    def key(self,vk):
        lp=1+(user.MapVirtualKeyW(vk,0)<<16)
        self.post(0x100,vk,lp);time.sleep(.035);self.post(0x101,vk,lp|0xc0000000);time.sleep(.04)
    def explorer(self,i):self.click(105,104+22*i)
    def palette(self,command):
        self.click(202,17);self.click(225,49)
        for c in command.lower():
            self.key(0xbe if c=='.' else ord(c.upper()))
        self.key(0x0d)
    def __exit__(self,kind,error,trace):
        try:
            if not kind and self.proc.poll() is None:self.post(0x10,0,0);self.proc.wait(timeout=8)
        finally:
            if self.proc.poll() is None:self.proc.terminate();self.proc.wait()

