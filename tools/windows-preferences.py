"""Verify settings-file commands, glyph hit testing, live reload and settings-scoped line wrapping."""
import json
import pathlib
import tempfile
import time
from windows_fixture import Window

def check_file(path,expected):
    for _ in range(25):
        if path.read_bytes()==expected:return
        time.sleep(.06)
    raise AssertionError((path.read_bytes(),expected))

with tempfile.TemporaryDirectory(prefix="rscode-settings-input-") as tmp:
    root=pathlib.Path(tmp);folder=root/"project";folder.mkdir();profile=root/"profile"
    (folder/".vscode").mkdir()
    settings=folder/".vscode/settings.json"
    source='''{
  // Keep this comment, the emoji 😀 and the trailing comma.
  "editor.wordWrapIndicator": false,
  "[rust]": {"editor.wordWrap": "wordWrapColumn","editor.wordWrapColumn": 14},
  "editor.showFoldingControls": "always",
}
'''.replace('\n','\r\n').encode('utf8')
    settings.write_bytes(source)
    code=folder/"a.rs";code.write_bytes(b"abcdefghijklmnopqrstuvwxyz1234567890\n")
    with Window(profile,folder,code) as w:
        # At fixed column 14, clicking the second visual row must edit the same logical line.
        w.click(w.left+83,119);w.key(0x37);w.click(53,17);w.click(76,127)
        actual=code.read_bytes()
        assert actual==b"abcdefghijklmn7opqrstuvwxyz1234567890\n",actual
        w.click(w.left+34,119);w.key(0x38);w.click(53,17);w.click(76,127)
        check_file(code,b"8")  # A click on the wrapped continuation selects the logical line including its newline.
        w.click(96,17);w.click(119,49);w.click(53,17);w.click(76,127);check_file(code,actual)
        w.palette("workbench.action.openWorkspaceSettingsFile")
        # Hovering the third settings row shows the preference icon in the glyph margin.
        x=w.left+9;y=137
        w.click(x,y);w.click(x+26,y+16)
        check_file(settings,source.replace(b'Indicator": false',b'Indicator": true'))
        # Choosing an enum value changes just the JSON string and keeps other settings intact.
        y=175
        w.click(x,y);w.click(x+24,y+16+26)
        check_file(settings,source.replace(b'Indicator": false',b'Indicator": true').replace(b'"always"',b'"never"'))
        w.palette("workbench.action.openSettingsJson")
        check_file(profile/"User/settings.json",b"{\n}")
    state=json.loads(next(profile.glob('User/workspaceStorage/*/layout.json')).read_bytes())
    views=[v for group in state['editors'].values() for p,v in group.items() if pathlib.PureWindowsPath(p).name=='a.rs']
    assert len(views)==1 and views[0]['wordWrap'] and views[0]['wordWrapOverride'] is None,views
    settings.write_bytes(settings.read_bytes().replace(b'"wordWrapColumn",',b'"off",'))
    with Window(profile,folder,code) as w:
        w.click(w.left+84,119);w.key(0x32);w.click(53,17);w.click(76,127)
        check_file(code,actual+b"2")
        w.click(96,17);w.click(119,49);w.click(53,17);w.click(76,127);check_file(code,actual)
        w.click(202,17);w.click(225,49+7*26)
    stored=json.loads(next(profile.glob('User/workspaceStorage/*/layout.json')).read_bytes())
    saved=next(v for group in stored['editors'].values() for p,v in group.items() if pathlib.PureWindowsPath(p).name=='a.rs')
    assert saved['wordWrapOverride'] is True and saved['wordWrap'],saved
    with Window(profile,folder,code) as w:
        w.click(202,17);w.click(225,49+7*26)
    stored=json.loads(next(profile.glob('User/workspaceStorage/*/layout.json')).read_bytes())
    saved=next(v for group in stored['editors'].values() for p,v in group.items() if pathlib.PureWindowsPath(p).name=='a.rs')
    assert saved['wordWrapOverride'] is None and not saved['wordWrap'],saved
    escaped=folder/"draft.json"
    escaped.write_bytes(b'    "alpha\\nbeta"\n')
    settings.write_text(json.dumps({"[json]":{"editor.wordWrap":"wordWrapColumn","editor.wordWrapColumn":30,"editor.wrappingIndent":"deepIndent","editor.wrapOnEscapedLineFeeds":True}}),encoding='utf8')
    with Window(root/"escaped-profile",folder,escaped) as w:
        # Clicking within virtual continuation indent must edit directly after the literal backslash-n.
        w.click(w.left+86,119);w.key(0x37);w.click(53,17);w.click(76,127)
        check_file(escaped,b'    "alpha\\n7beta"\n')
    print("PASS: escaped line feed and deep indent hit test, wrapped gutter selection, persisted overrides and workspace language override, glyph column mouse menu, JSONC-preserving boolean/enum edits and user settings creation")

