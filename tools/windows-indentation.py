"""Compare model indentation with the text edited, folded and painted in real Windows windows."""
import ctypes as ct
import json
import pathlib
import subprocess
import time
from windows_fixture import Window, binary, private_workspace, user, wt

def save(w, path, expected):
    w.click(53, 17)
    w.click(76, 127)
    until = time.monotonic() + 4
    while time.monotonic() < until:
        try:
            if path.read_bytes() == expected.encode():
                return
        except (PermissionError, FileNotFoundError):
            pass
        time.sleep(.05)
    raise AssertionError((path.name, path.read_bytes(), expected))

def undo(w):
    w.click(96, 17)
    w.click(119, 49)

def status(w):
    rect = wt.RECT()
    user.GetClientRect(w.hwnd, ct.byref(rect))
    w.click(w.width - 185, rect.bottom / w.scale - 17)

def pick(w, n):
    w.key(ord(str(n)))
    w.key(0x0d)

def capture(folder, path, root, tab, scale, scene='advanced'):
    out = root / f'layout-{tab}-{scale}.json'
    startup = subprocess.STARTUPINFO()
    startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
    startup.wShowWindow = 0
    subprocess.run([str(binary), '--layout-check', str(folder), str(path), scene, str(scale), str(out)],
                   startupinfo=startup, timeout=45, check=True)
    assert out.with_suffix('.png').stat().st_size > 1000
    return json.loads(out.read_bytes())

with private_workspace('rscode-indentation-') as tmp:
    root = pathlib.Path(tmp)
    folder = root / 'folder'
    folder.mkdir()
    config = folder / '.vscode/settings.json'
    config.parent.mkdir()
    options = {'editor.detectIndentation': False, 'editor.tabSize': 4, 'editor.insertSpaces': True}
    config.write_text(json.dumps(options), encoding='utf8')
    native = folder / 'sample.txt'
    original = '\talpha\r\n\tbeta'
    native.write_bytes(original.encode())
    with Window(root/'pick', folder, native) as w:
        status(w)
        w.key(0x0d)  # Indent Using Spaces
        pick(w, 6)
        w.palette('editor.action.changeTabDisplaySize')
        pick(w, 2)
        w.key(0x27)  # after the first tab, visible column 2
        w.key(0x09)
        save(w, native, '\t    alpha\r\n\tbeta')
        w.key(0x08)
        save(w, native, 'alpha\r\n\tbeta')  # previous indent stop is visible column zero
        undo(w)
        save(w, native, '\t    alpha\r\n\tbeta')
        w.key(0x38)
        save(w, native, '\t    8alpha\r\n\tbeta')  # undo restored the original caret
        undo(w)
        undo(w)
        save(w, native, original)
        w.palette('editor.action.indentationToSpaces')
        save(w, native, '  alpha\r\n  beta')
        w.palette('editor.action.indentationToTabs')
        save(w, native, original)
        w.palette('editor.action.indentUsingSpaces')
        w.key(0x1b)
        w.palette('workbench.action.splitEditor')
        w.key(0x09)
        save(w, native, '\t\talpha\r\n\tbeta')
    native.write_bytes(b'x\r\n  a\r\n    b')
    with Window(root/'detect', folder, native) as w:
        w.palette('editor.action.detectIndentation')
        w.key(0x09)
        save(w, native, '  x\r\n  a\r\n    b')
    doc = folder/'data.json'
    doc.write_bytes(b'[\r\n    ')
    with Window(root/'close', folder, doc) as w:
        w.key(0x28)
        w.key(0x23)
        w.key(0xdd)
        save(w, doc, '[\r\n]')
        undo(w)
        save(w, doc, '[\r\n    ')
    doc.write_bytes(b'[]')
    with Window(root/'enter', folder, doc) as w:
        w.key(0x27)
        w.key(0x0d)
        w.key(0x37)
        save(w, doc, '[\r\n    7\r\n]')
    doc.write_bytes(b'{"a":[1]}')
    with Window(root/'format', folder, doc) as w:
        w.palette('editor.action.indentUsingSpaces')
        pick(w, 3)
        w.palette('editor.action.changeTabDisplaySize')
        pick(w, 8)
        w.palette('editor.action.formatDocument')
        time.sleep(.3)
        save(w, doc, '{\r\n   "a": [\r\n      1\r\n   ]\r\n}')
    rust = folder/'main.rs'
    rust.write_bytes(b'fn f() {\r\n// }\r\nlet text = "{";\r\nwork();\r\n}')
    with Window(root/'tokens', folder, rust) as w:
        w.palette('editor.action.reindentlines')
        save(w, rust, 'fn f() {\r\n    // }\r\n    let text = "{";\r\n    work();\r\n}')
    reference = json.loads((pathlib.Path(__file__).resolve().parents[1]/'tests/fixtures/indent.json').read_bytes())
    for case in reference['pasteFlows'][:4]:
        rust.write_bytes(case['before']['text'].encode())
        config.write_text(json.dumps({**options,'editor.tabSize':case['tab'],'editor.indentSize':case['indent'],
                                      'editor.autoIndentOnPaste':case['enabled'],'editor.autoIndent':case['auto'],
                                      'editor.insertSpaces':case['spaces']}),encoding='utf8')
        report=capture(folder,rust,root,case['tab'],1,'indent-paste')['paste']
        assert report == {k:case[k] for k in ['after','undos','redos']}, (case['auto'],report)
    widths = {}
    for case in reference['folds']:
        tab = case['tab']
        native.write_bytes(case['text'].encode())
        options.update({'editor.tabSize':tab, 'editor.wordWrap':'wordWrapColumn', 'editor.wordWrapColumn':12,
                        'editor.wrappingStrategy':'simple', 'editor.wrappingIndent':'none', 'editor.fontFamily':'Consolas'})
        config.write_text(json.dumps(options), encoding='utf8')
        for scale in [1, 1.5]:
            a = capture(folder, native, root, tab, scale)['advanced']
            assert (a['tabSize'], a['indentSize'], a['insertSpaces']) == (tab, tab, True)
            assert a['folds'] == case['regions'], a['folds']
            row = a['rows'][2]
            left = row['samples'][0]
            after = row['samples'][1]
            assert after[0] == after[2] and abs(after[1] - left[1] - tab*a['space']) < 1, row
            widths[tab] = a['lines'][-1]['breaks']
            assert widths[tab] == case['breaks'], (tab, widths[tab], case['breaks'])
            if scale == 1:
                with Window(root/f'hit-{tab}', folder, native) as w:
                    w.click(row['x'] + after[1] + .3, row['y'] + row['h']/2)
                    w.key(0x39)
                    save(w, native, case['text'].replace('\tbody', '\t9body'))
                native.write_bytes(case['text'].encode())
    assert widths[2] != widths[6], widths
print('Passed native indentation pickers, edits and undo, shared model options, language rules, folding, wrapping and tab hit tests.')

