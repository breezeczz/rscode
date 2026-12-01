"""Verify registered caret commands in a private native window."""
import pathlib
import tempfile
from windows_fixture import Window

def save(w):
    w.click(53,17);w.click(76,127)

with tempfile.TemporaryDirectory(prefix='rscode-caret-') as tmp:
    root=pathlib.Path(tmp);folder=root/'project';folder.mkdir()
    file=folder/'letters.txt'
    file.write_bytes('A😀中Z\r\nabcde'.encode('utf8'))
    with Window(root/'profile',folder,file) as w:
        w.key(0x24);w.key(0x27);w.key(0x27)
        w.palette('editor.action.transposeLetters');save(w)
        assert file.read_bytes()=='A中😀Z\r\nabcde'.encode('utf8')
        w.click(96,17);w.click(119,49);save(w)
        assert file.read_bytes()=='A😀中Z\r\nabcde'.encode('utf8')
        w.key(0x28);w.key(0x24);w.key(0x27)
        w.palette('cursorRightSelect');w.palette('cursorRightSelect')
        w.palette('editor.action.moveCarretLeftAction');save(w)
        assert file.read_bytes()=='A😀中Z\r\nbcade'.encode('utf8')
        w.palette('editor.action.moveCarretRightAction');save(w)
        w.key(0x37);save(w)
        assert file.read_bytes()=='A😀中Z\r\na7de'.encode('utf8')
    print('PASS: native Transpose Letters and Undo on emoji, both Move Selected Text commands and typing over the retained selection')
