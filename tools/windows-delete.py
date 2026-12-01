"""Check the packaged editor's Backspace/Delete keys, command palette, and pairing in private windows."""
import json
import pathlib
import subprocess
import time
from windows_fixture import Window, binary, private_workspace

def save(w, path, expected):
    w.click(53,17)
    w.click(76,127)
    deadline=time.monotonic()+4
    while time.monotonic()<deadline:
        try:
            if path.read_bytes()==expected.encode('utf8'):
                return
        except OSError:
            pass
        time.sleep(.05)
    raise AssertionError((path.name,path.read_bytes(),expected))

def undo(w):
    w.click(96,17)
    w.click(119,49)

def all_text(w):
    w.click(96,17)
    w.click(119,49+5*26)

def geometry(folder,path,out):
    startup=subprocess.STARTUPINFO()
    startup.dwFlags|=subprocess.STARTF_USESHOWWINDOW
    startup.wShowWindow=0
    subprocess.run([str(binary),'--layout-check',str(folder),str(path),'advanced', '1',str(out)],
                   startupinfo=startup,check=True,timeout=25)
    return json.loads(out.read_bytes())['advanced']['rows'][0]

with private_workspace('rscode-delete-') as tmp:
    root=pathlib.Path(tmp)
    project=root/'project'
    project.mkdir()
    cfg=project/'.vscode/settings.json'
    cfg.parent.mkdir()
    settings={'editor.detectIndentation':False,'editor.tabSize':4,'editor.indentSize':4,
              'editor.trimWhitespaceOnDelete':True,'editor.stickyTabStops':True}
    cfg.write_text(json.dumps(settings),encoding='utf8')
    path=project/'native.txt'
    original='e\u0301👩‍💻👶🏽\r\n    界'
    path.write_bytes(original.encode())
    with Window(root/'unicode',project,path) as w:
        w.key(0x23)
        w.key(0x08)
        w.key(0x08)
        save(w,path,'e\u0301👩\r\n    界')
        undo(w)
        save(w,path,original)
        w.palette('deleteRight')
        save(w,path,'e\u0301👩‍💻👶🏽界')
        undo(w)
        w.key(0x24)
        w.key(0x27)
        w.palette('deleteLeft')
        save(w,path,'e👩‍💻👶🏽\r\n    界')
        undo(w)
        w.key(0x24)
        w.key(0x2e)
        save(w,path,'👩‍💻👶🏽\r\n    界')
    path.write_bytes(b' \t  abc')
    row=geometry(project,path,root/'geometry.json')
    with Window(root/'sticky',project,path) as w:
        # The first space is nearer to the previous tab boundary. The next tab ends at column four.
        pos=row['samples'][1][1]
        w.click(row['x']+pos+.05,row['y']+row['h']/2)
        w.key(0x58)
        save(w,path,'x \t  abc')
        undo(w)
        w.key(0x2e)
        save(w,path,'  abc')
    rust=project/'pairs.rs'
    rust.write_bytes(b'')
    with Window(root/'automatic',project,rust) as w:
        w.key(0xdb)
        save(w,rust,'[]')
        w.key(0xdb)
        w.key(0x58)
        w.key(0x08)
        w.key(0xdd)
        save(w,rust,'[[]]')
        w.key(0xdd)
        w.key(0x37)
        save(w,rust,'[[]]7')
    rust.write_bytes(b'')
    with Window(root/'pair-delete',project,rust) as w:
        w.key(0xdb)
        w.key(0x08)
        w.key(0x31)
        save(w,rust,'1')
        undo(w)
        undo(w)
        save(w,rust,'[]')
        w.key(0x08)
        save(w,rust,']')
    rust.write_bytes(b'')
    with Window(root/'owner',project,rust) as w:
        w.key(0xdb)
        w.palette('workbench.action.splitEditor')
        w.key(0x08)
        save(w,rust,']')
    rust.write_bytes('中\r\n😀'.encode())
    with Window(root/'surround',project,rust) as w:
        all_text(w)
        w.key(0xdb)
        save(w,rust,'[中\r\n😀]')
        w.key(0x37)
        save(w,rust,'[7]')
        undo(w)
        undo(w)
        save(w,rust,'中\r\n😀')
    rust.write_bytes(b'[]')
    with Window(root/'existing',project,rust) as w:
        w.key(0x27)
        w.key(0x08)
        save(w,rust,']')
    settings['editor.autoClosingDelete']='always'
    cfg.write_text(json.dumps(settings),encoding='utf8')
    rust.write_bytes(b'[]')
    with Window(root/'always',project,rust) as w:
        w.key(0x27)
        w.key(0x08)
        save(w,rust,'')
    # A stray closing bracket after the caret can balance a newly typed opener.
    rust.write_bytes(b'  ]')
    with Window(root/'balance',project,rust) as w:
        w.key(0xdb)
        save(w,rust,'[  ]')
print('PASS: native UTF-16 deletion and undo stops, smart join, sticky mouse and Delete, tracked pairs, split ownership, selection surround and unmatched closing brackets')

