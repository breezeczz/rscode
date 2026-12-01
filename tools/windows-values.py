"""Exercise the original previous/next command IDs on the native editor and check the bytes on disk."""
import pathlib
import tempfile
from windows_fixture import Window

def save(w):
    w.click(53,17);w.click(76,127)

with tempfile.TemporaryDirectory(prefix='rscode-value-replace-') as tmp:
    root=pathlib.Path(tmp);folder=root/'project';folder.mkdir();file=folder/'sample.rs'
    file.write_bytes(b'flag = true\r\nn = 19')
    with Window(root/'profile',folder,file) as w:
        w.key(0x24)
        for _ in range(8):w.key(0x27)
        w.palette('editor.action.inPlaceReplace.down');save(w)
        assert file.read_bytes()==b'flag = false\r\nn = 19'
        w.palette('editor.action.inPlaceReplace.up');save(w)
        assert file.read_bytes()==b'flag = true\r\nn = 19'
        w.click(96,17);w.click(119,49);save(w)
        assert file.read_bytes()==b'flag = false\r\nn = 19'
        # Undo restores the original selected word. Typing replaces that word.
        w.key(0x37);save(w)
        assert file.read_bytes()==b'flag = 7\r\nn = 19'
        w.key(0x28);w.key(0x23);w.key(0x25)
        w.palette('editor.action.inPlaceReplace.up');save(w)
        assert file.read_bytes()==b'flag = 7\r\nn = 18'
        w.palette('editor.action.smartSelect.expand')
        w.palette('editor.action.inPlaceReplace.down');save(w)
        assert file.read_bytes()==b'flag = 7\r\nn = 19'
        w.key(0x38);save(w)
        assert file.read_bytes()==b'flag = 7\r\nn = 8'
        w.click(96,17);w.click(119,49+5*26)
        w.palette('editor.action.inPlaceReplace.down');save(w)
        assert file.read_bytes()==b'flag = 7\r\nn = 8'
    print('PASS: boolean cycling and undo, retained selection, individual digit and full number, multi-line no-op and CRLF preservation')
